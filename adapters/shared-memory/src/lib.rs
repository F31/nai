//! Read-only view of another process's named shared memory.
//!
//! The avatar worker publishes its frame pool under a name; this adapter opens
//! that mapping and hands back bounded copies. It is the one leaf adapter that
//! opts out of the workspace `unsafe_code = "forbid"` lint because a named
//! mapping can only be opened through the operating system ABI. Everything
//! unsafe lives in the `platform` module; callers get a safe, bounds-checked
//! surface and every other crate in the workspace still forbids `unsafe`.
//!
//! On Windows the view is capped at the announced byte count, so a peer that
//! claims more than it mapped fails to map instead of reaching past its pool.
//! On POSIX the same name is read from `/dev/shm`.

/// Why a view could not be opened or could not satisfy a copy.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Failure {
    /// The mapping does not exist, is not readable, or is smaller than announced.
    Unavailable,
    /// The requested slice lies outside the announced byte count.
    OutOfBounds,
}

pub struct View {
    len: usize,
    platform: platform::View,
}

impl View {
    /// Open the mapping `name` and cap the view at `bytes`.
    pub fn open(name: &str, bytes: u64) -> Result<Self, Failure> {
        if name.is_empty() || !name.is_ascii() || name.len() > 128 {
            return Err(Failure::Unavailable);
        }
        let len = usize::try_from(bytes).map_err(|_| Failure::Unavailable)?;
        if len == 0 {
            return Err(Failure::Unavailable);
        }
        Ok(Self {
            len,
            platform: platform::View::open(name, len)?,
        })
    }
    /// Copy `size` bytes starting at `offset`, refusing anything past the pool.
    pub fn copy(&self, offset: u64, size: u64) -> Result<Vec<u8>, Failure> {
        let end = offset.checked_add(size).ok_or(Failure::OutOfBounds)?;
        if size == 0 || end > self.len as u64 {
            return Err(Failure::OutOfBounds);
        }
        let mut bytes = vec![0u8; size as usize];
        self.platform.copy(offset as usize, &mut bytes)?;
        Ok(bytes)
    }
}

#[cfg(windows)]
mod platform {
    use super::Failure;
    use core::ffi::c_void;

    type Handle = *mut c_void;
    const FILE_MAP_READ: u32 = 0x0004;
    /// `SECTION_QUERY` is what makes the section size readable; `FILE_MAP_COPY`
    /// shares the same bit but no view here is ever mapped copy-on-write.
    const SECTION_QUERY: u32 = 0x0001;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenFileMappingW(access: u32, inherit: i32, name: *const u16) -> Handle;
        fn MapViewOfFile(
            handle: Handle,
            access: u32,
            high: u32,
            low: u32,
            bytes: usize,
        ) -> *const c_void;
        fn UnmapViewOfFile(base: *const c_void) -> i32;
        fn CloseHandle(handle: Handle) -> i32;
    }

    /// Section size is only readable through the native query; `MapViewOfFile`
    /// rounds a view up to a page and happily maps past a smaller section.
    #[repr(C)]
    struct SectionBasicInformation {
        base: *const c_void,
        attributes: u32,
        _pad: u32,
        size: i64,
    }

    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtQuerySection(
            handle: Handle,
            class: u32,
            information: *mut c_void,
            length: usize,
            returned: *mut usize,
        ) -> i32;
    }

    fn section_bytes(handle: Handle) -> Option<u64> {
        let mut information = SectionBasicInformation {
            base: std::ptr::null(),
            attributes: 0,
            _pad: 0,
            size: 0,
        };
        let mut returned = 0usize;
        // SAFETY: `information` is the documented basic-information record and
        // `returned` outlives the call.
        let status = unsafe {
            NtQuerySection(
                handle,
                0,
                (&mut information as *mut SectionBasicInformation).cast(),
                size_of::<SectionBasicInformation>(),
                &mut returned,
            )
        };
        (status == 0 && information.size > 0).then_some(information.size as u64)
    }

    pub struct View {
        base: *const u8,
        handle: Handle,
    }
    // SAFETY: the view is immutable and every copy is bounded by the `len`
    // the caller checked before reaching this module.
    unsafe impl Send for View {}
    unsafe impl Sync for View {}

    impl View {
        pub fn open(name: &str, len: usize) -> Result<Self, Failure> {
            let wide = name
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect::<Vec<_>>();
            // SAFETY: `wide` is a NUL-terminated UTF-16 literal owned by this frame.
            let handle = unsafe { OpenFileMappingW(FILE_MAP_READ | SECTION_QUERY, 0, wide.as_ptr()) };
            if handle.is_null() {
                return Err(Failure::Unavailable);
            }
            // SAFETY: a non-null handle from the call above with read access.
            // Capping the view at `len` also rejects pools smaller than announced.
            let base = unsafe { MapViewOfFile(handle, FILE_MAP_READ, 0, 0, len) as *const u8 };
            if base.is_null() {
                // SAFETY: `handle` is a live handle we just opened.
                unsafe { CloseHandle(handle) };
                return Err(Failure::Unavailable);
            }
            if section_bytes(handle) != Some(len as u64) {
                // SAFETY: both came from the pair opened above.
                unsafe {
                    UnmapViewOfFile(base.cast());
                    CloseHandle(handle);
                }
                return Err(Failure::Unavailable);
            }
            Ok(Self { base, handle })
        }
        pub fn copy(&self, offset: usize, out: &mut [u8]) -> Result<(), Failure> {
            // SAFETY: `offset + out.len()` was checked against the mapping length
            // by `View::copy`, and the view is read-only for its whole lifetime.
            unsafe {
                std::ptr::copy_nonoverlapping(self.base.add(offset), out.as_mut_ptr(), out.len())
            };
            Ok(())
        }
    }

    impl Drop for View {
        fn drop(&mut self) {
            // SAFETY: both came from the pair created in `open`.
            unsafe {
                UnmapViewOfFile(self.base.cast());
                CloseHandle(self.handle);
            }
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::Failure;
    use std::fs::File;
    use std::os::unix::fs::FileExt;

    pub struct View {
        file: File,
    }

    impl View {
        pub fn open(name: &str, len: usize) -> Result<Self, Failure> {
            let file =
                File::open(format!("/dev/shm/{name}")).map_err(|_| Failure::Unavailable)?;
            if file.metadata().map_err(|_| Failure::Unavailable)?.len() != len as u64 {
                return Err(Failure::Unavailable);
            }
            Ok(Self { file })
        }
        pub fn copy(&self, offset: usize, out: &mut [u8]) -> Result<(), Failure> {
            self.file
                .read_exact_at(out, offset as u64)
                .map_err(|_| Failure::Unavailable)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_and_sizes_outside_the_contract_are_refused() {
        assert_eq!(View::open("", 4096).err(), Some(Failure::Unavailable));
        assert_eq!(View::open("bad name", 4096).err(), Some(Failure::Unavailable));
        assert_eq!(View::open("ok", 0).err(), Some(Failure::Unavailable));
        assert_eq!(
            View::open(&"n".repeat(129), 4096).err(),
            Some(Failure::Unavailable)
        );
    }
    #[cfg(windows)]
    #[test]
    fn a_named_pool_is_bounded_by_the_announced_size() {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        type Handle = *mut core::ffi::c_void;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn CreateFileMappingW(
                file: Handle,
                attributes: *mut core::ffi::c_void,
                protect: u32,
                high: u32,
                low: u32,
                name: *const u16,
            ) -> Handle;
            fn MapViewOfFile(
                handle: Handle,
                access: u32,
                high: u32,
                low: u32,
                bytes: usize,
            ) -> *const core::ffi::c_void;
            fn UnmapViewOfFile(base: *const core::ffi::c_void) -> i32;
            fn CloseHandle(handle: Handle) -> i32;
        }
        const PAGE_READWRITE: u32 = 0x04;
        const FILE_MAP_ALL_ACCESS: u32 = 0x000f_001f;
        let pool = 3u64 * 4096;
        let name = format!("nai_shared_memory_{}", std::process::id());
        let wide = OsStr::new(&name)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect::<Vec<_>>();
        let (handle, view) = unsafe {
            let handle = CreateFileMappingW(
                usize::MAX as Handle,
                std::ptr::null_mut(),
                PAGE_READWRITE,
                (pool >> 32) as u32,
                pool as u32,
                wide.as_ptr(),
            );
            assert!(!handle.is_null());
            let view = MapViewOfFile(handle, FILE_MAP_ALL_ACCESS, 0, 0, pool as usize);
            assert!(!view.is_null());
            (handle, view)
        };
        let mut slots = vec![0u8; pool as usize];
        for (index, byte) in slots.iter_mut().enumerate() {
            *byte = (index % 251) as u8;
        }
        unsafe { std::ptr::copy_nonoverlapping(slots.as_ptr(), view.cast_mut().cast(), pool as usize) };
        let opened = View::open(&name, pool).unwrap();
        assert_eq!(opened.copy(4096, 4096).unwrap(), slots[4096..8192]);
        assert_eq!(opened.copy(8192, 4096).unwrap(), slots[8192..]);
        assert_eq!(opened.copy(8192, 8192).err(), Some(Failure::OutOfBounds));
        assert_eq!(opened.copy(u64::MAX, 1).err(), Some(Failure::OutOfBounds));
        assert_eq!(opened.copy(0, 0).err(), Some(Failure::OutOfBounds));
        // A peer claiming a different pool size than the worker mapped is refused
        // in both directions, exactly as the retired copier did.
        assert_eq!(View::open(&name, pool + 1).err(), Some(Failure::Unavailable));
        assert_eq!(View::open(&name, pool - 4096).err(), Some(Failure::Unavailable));
        drop(opened);
        unsafe {
            UnmapViewOfFile(view.cast());
            CloseHandle(handle);
        }
    }
}
