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

/// Names follow the same bounded contract for every role: non-empty ASCII
/// without spaces, at most 128 bytes.
fn validate_name(name: &str) -> Result<usize, Failure> {
    if name.is_empty()
        || !name.is_ascii()
        || name.len() > 128
        || name.bytes().any(|byte| byte.is_ascii_whitespace())
    {
        return Err(Failure::Unavailable);
    }
    Ok(name.len())
}

fn validate_len(bytes: u64) -> Result<usize, Failure> {
    if bytes == 0 {
        return Err(Failure::Unavailable);
    }
    usize::try_from(bytes).map_err(|_| Failure::Unavailable)
}

/// Read-write owner of a named mapping this process created. The stage mirror
/// channel is owned by the desktop process: it creates the mapping, hands the
/// name to the engine through the session profile, and reads frames back.
pub struct Owner {
    len: usize,
    platform: platform::Owner,
}

impl Owner {
    /// Create (or fail if it already exists) a mapping of exactly `bytes`.
    pub fn create(name: &str, bytes: u64) -> Result<Self, Failure> {
        validate_name(name)?;
        let len = validate_len(bytes)?;
        Ok(Self {
            len,
            platform: platform::Owner::create(name, len)?,
        })
    }
    /// Total usable byte count of this mapping.
    pub fn byte_len(&self) -> usize {
        self.len
    }
    /// Copy `bytes` into the mapping at `offset`, refusing to write past it.
    pub fn write(&self, offset: usize, bytes: &[u8]) -> Result<(), Failure> {
        self.platform
            .write(self.bounds(offset, bytes.len())?, bytes)
    }
    /// Copy out of the mapping at `offset`, refusing anything past it.
    pub fn read(&self, offset: usize, out: &mut [u8]) -> Result<(), Failure> {
        self.platform.read(self.bounds(offset, out.len())?, out)
    }
    fn bounds(&self, offset: usize, size: usize) -> Result<usize, Failure> {
        if size == 0 || offset.checked_add(size).is_none_or(|end| end > self.len) {
            return Err(Failure::OutOfBounds);
        }
        Ok(offset)
    }
}

/// Writable view of a mapping another process created (the engine publishes
/// presentation frames into the desktop-owned stage mirror through this).
pub struct Writer {
    len: usize,
    platform: platform::Writer,
}

impl Writer {
    /// Open the mapping `name` for writing, capped and size-verified at `bytes`.
    pub fn open(name: &str, bytes: u64) -> Result<Self, Failure> {
        validate_name(name)?;
        let len = validate_len(bytes)?;
        Ok(Self {
            len,
            platform: platform::Writer::open(name, len)?,
        })
    }
    /// Copy `bytes` into the mapping at `offset`, refusing to write past it.
    pub fn write(&self, offset: usize, bytes: &[u8]) -> Result<(), Failure> {
        if bytes.is_empty()
            || offset
                .checked_add(bytes.len())
                .is_none_or(|end| end > self.len)
        {
            return Err(Failure::OutOfBounds);
        }
        self.platform.write(offset, bytes)
    }
}

/// Hide the native window behind a raw handle (`HWND` on Windows, passed
/// through opaquely). This lives here only because the workspace forbids
/// `unsafe` everywhere except this adapter's `platform` module; the shared
/// surface stays a plain, safe function.
pub fn hide_window(handle: usize) -> bool {
    platform::hide_window(handle)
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
    const FILE_MAP_WRITE: u32 = 0x0002;
    const FILE_MAP_ALL_ACCESS: u32 = 0x000F_001F;
    const PAGE_READWRITE: u32 = 0x0004;
    /// `SECTION_QUERY` is what makes the section size readable; `FILE_MAP_COPY`
    /// shares the same bit but no view here is ever mapped copy-on-write.
    const SECTION_QUERY: u32 = 0x0001;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenFileMappingW(access: u32, inherit: i32, name: *const u16) -> Handle;
        fn CreateFileMappingW(
            file: Handle,
            attributes: *mut c_void,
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
            let handle =
                unsafe { OpenFileMappingW(FILE_MAP_READ | SECTION_QUERY, 0, wide.as_ptr()) };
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

    fn wide_name(name: &str) -> Vec<u16> {
        name.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub struct Owner {
        base: *mut u8,
        handle: Handle,
    }
    // SAFETY: the mapping is process-private unless the name is shared; all
    // access goes through bounds-checked `read`/`write` on a stable mapping.
    unsafe impl Send for Owner {}
    unsafe impl Sync for Owner {}

    impl Owner {
        pub fn create(name: &str, len: usize) -> Result<Self, Failure> {
            let wide = wide_name(name);
            // SAFETY: `wide` is a NUL-terminated UTF-16 literal owned by this frame.
            let handle = unsafe {
                CreateFileMappingW(
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    PAGE_READWRITE,
                    (len >> 32) as u32,
                    len as u32,
                    wide.as_ptr(),
                )
            };
            if handle.is_null() {
                return Err(Failure::Unavailable);
            }
            // SAFETY: a non-null handle from the call above with full access.
            let base = unsafe { MapViewOfFile(handle, FILE_MAP_ALL_ACCESS, 0, 0, len) as *mut u8 };
            if base.is_null() {
                // SAFETY: `handle` is a live handle we just created.
                unsafe { CloseHandle(handle) };
                return Err(Failure::Unavailable);
            }
            if section_bytes(handle).is_none_or(|size| size < len as u64) {
                // SAFETY: both came from the pair created above.
                unsafe {
                    UnmapViewOfFile(base.cast());
                    CloseHandle(handle);
                }
                return Err(Failure::Unavailable);
            }
            Ok(Self { base, handle })
        }
        pub fn write(&self, offset: usize, bytes: &[u8]) -> Result<(), Failure> {
            // SAFETY: bounds were checked by `Owner::write` against the mapping.
            unsafe {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), self.base.add(offset), bytes.len())
            };
            Ok(())
        }
        pub fn read(&self, offset: usize, out: &mut [u8]) -> Result<(), Failure> {
            // SAFETY: bounds were checked by `Owner::read` against the mapping.
            unsafe {
                std::ptr::copy_nonoverlapping(self.base.add(offset), out.as_mut_ptr(), out.len())
            };
            Ok(())
        }
    }

    impl Drop for Owner {
        fn drop(&mut self) {
            // SAFETY: both came from the pair created in `create`.
            unsafe {
                UnmapViewOfFile(self.base.cast());
                CloseHandle(self.handle);
            }
        }
    }

    pub struct Writer {
        base: *mut u8,
        handle: Handle,
    }
    // SAFETY: writes go through bounds-checked `write` on a stable mapping.
    unsafe impl Send for Writer {}
    unsafe impl Sync for Writer {}

    impl Writer {
        pub fn open(name: &str, len: usize) -> Result<Self, Failure> {
            let wide = wide_name(name);
            // SAFETY: `wide` is a NUL-terminated UTF-16 literal owned by this frame.
            let handle =
                unsafe { OpenFileMappingW(FILE_MAP_WRITE | SECTION_QUERY, 0, wide.as_ptr()) };
            if handle.is_null() {
                return Err(Failure::Unavailable);
            }
            // SAFETY: a non-null handle from the call above; FILE_MAP_WRITE on a
            // PAGE_READWRITE section grants read/write to the mapped view.
            let base = unsafe { MapViewOfFile(handle, FILE_MAP_WRITE, 0, 0, len) as *mut u8 };
            if base.is_null() {
                // SAFETY: `handle` is a live handle we just opened.
                unsafe { CloseHandle(handle) };
                return Err(Failure::Unavailable);
            }
            // The section is page-granular, so an equal-or-larger section with a
            // view capped at `len` is the correct acceptance: a view larger than
            // the section fails inside MapViewOfFile itself.
            if section_bytes(handle).is_none_or(|size| size < len as u64) {
                // SAFETY: both came from the pair opened above.
                unsafe {
                    UnmapViewOfFile(base.cast());
                    CloseHandle(handle);
                }
                return Err(Failure::Unavailable);
            }
            Ok(Self { base, handle })
        }
        pub fn write(&self, offset: usize, bytes: &[u8]) -> Result<(), Failure> {
            // SAFETY: bounds were checked by `Writer::write` against the mapping.
            unsafe {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), self.base.add(offset), bytes.len())
            };
            Ok(())
        }
    }

    impl Drop for Writer {
        fn drop(&mut self) {
            // SAFETY: both came from the pair opened in `open`.
            unsafe {
                UnmapViewOfFile(self.base.cast());
                CloseHandle(self.handle);
            }
        }
    }

    const SW_HIDE: i32 = 0;

    // `raw-dylib` generates the import entry directly, so linking does not
    // depend on an SDK import library being discoverable at link time. The
    // DLL export is plain `ShowWindow` — user32 has no `ShowWindowW` suffix
    // variant for this one, and importing the missing name fails the process
    // at load with STATUS_ENTRYPOINT_NOT_FOUND.
    #[link(name = "user32", kind = "raw-dylib")]
    unsafe extern "system" {
        fn ShowWindow(handle: Handle, command: i32) -> i32;
    }

    /// Hide the native window behind a raw handle. Returns whether Windows
    /// accepted the request; a stale handle simply reports `false`.
    pub fn hide_window(handle: usize) -> bool {
        if handle == 0 {
            return false;
        }
        // SAFETY: `handle` is a foreign-owned `HWND` passed through opaquely;
        // `ShowWindow` never dereferences it on the caller's behalf.
        unsafe { ShowWindow(handle as Handle, SW_HIDE) != 0 }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::Failure;
    use std::fs::{File, OpenOptions};
    use std::os::unix::fs::FileExt;

    fn shm_path(name: &str) -> String {
        format!("/dev/shm/{name}")
    }

    pub struct Owner {
        file: File,
    }

    impl Owner {
        pub fn create(name: &str, len: usize) -> Result<Self, Failure> {
            let path = shm_path(name);
            if std::fs::exists(&path).unwrap_or(true) {
                return Err(Failure::Unavailable);
            }
            let file = OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .open(&path)
                .map_err(|_| Failure::Unavailable)?;
            file.set_len(len as u64).map_err(|_| Failure::Unavailable)?;
            Ok(Self { file })
        }
        pub fn write(&self, offset: usize, bytes: &[u8]) -> Result<(), Failure> {
            self.file
                .write_all_at(bytes, offset as u64)
                .map_err(|_| Failure::Unavailable)
        }
        pub fn read(&self, offset: usize, out: &mut [u8]) -> Result<(), Failure> {
            self.file
                .read_exact_at(out, offset as u64)
                .map_err(|_| Failure::Unavailable)
        }
    }

    pub struct Writer {
        file: File,
    }

    impl Writer {
        pub fn open(name: &str, len: usize) -> Result<Self, Failure> {
            let file = OpenOptions::new()
                .read(true)
                .write(true)
                .open(shm_path(name))
                .map_err(|_| Failure::Unavailable)?;
            if file.metadata().map_err(|_| Failure::Unavailable)?.len() != len as u64 {
                return Err(Failure::Unavailable);
            }
            Ok(Self { file })
        }
        pub fn write(&self, offset: usize, bytes: &[u8]) -> Result<(), Failure> {
            self.file
                .write_all_at(bytes, offset as u64)
                .map_err(|_| Failure::Unavailable)
        }
    }

    pub struct View {
        file: File,
    }

    impl View {
        pub fn open(name: &str, len: usize) -> Result<Self, Failure> {
            let file = File::open(format!("/dev/shm/{name}")).map_err(|_| Failure::Unavailable)?;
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

    /// No window system abstraction on POSIX: callers treat `false` as "the
    /// native window stays as-is".
    pub fn hide_window(_handle: usize) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_and_sizes_outside_the_contract_are_refused() {
        assert_eq!(View::open("", 4096).err(), Some(Failure::Unavailable));
        assert_eq!(
            View::open("bad name", 4096).err(),
            Some(Failure::Unavailable)
        );
        assert_eq!(View::open("ok", 0).err(), Some(Failure::Unavailable));
        assert_eq!(
            View::open(&"n".repeat(129), 4096).err(),
            Some(Failure::Unavailable)
        );
        assert_eq!(
            Owner::create("bad name", 4096).err(),
            Some(Failure::Unavailable)
        );
        assert_eq!(Owner::create("", 4096).err(), Some(Failure::Unavailable));
        assert_eq!(Owner::create("ok", 0).err(), Some(Failure::Unavailable));
        assert_eq!(
            Writer::open("missing-pool", 4096).err(),
            Some(Failure::Unavailable)
        );
    }
    #[test]
    fn writes_and_reads_are_bounded_by_the_mapping() {
        let name = format!("nai-shared-memory-test-{}", std::process::id());
        let owner = Owner::create(&name, 128).expect("owner");
        assert_eq!(owner.byte_len(), 128);
        owner.write(0, &[1, 2, 3, 4]).expect("write head");
        owner.write(124, &[9, 9, 9, 9]).expect("write tail");
        let mut out = [0u8; 4];
        owner.read(124, &mut out).expect("read tail");
        assert_eq!(out, [9, 9, 9, 9]);
        assert_eq!(
            owner.write(126, &[1, 2, 3, 4]).err(),
            Some(Failure::OutOfBounds)
        );
        assert_eq!(owner.read(126, &mut out).err(), Some(Failure::OutOfBounds));
        assert_eq!(owner.write(0, &[]).err(), Some(Failure::OutOfBounds));
        let writer = Writer::open(&name, 128).expect("writer");
        writer.write(4, &[5, 6, 7, 8]).expect("writer write");
        owner.read(0, &mut out).expect("read head");
        assert_eq!(out, [1, 2, 3, 4]);
        let mut tail = [0u8; 8];
        owner.read(120, &mut tail).expect("read head after writer");
        assert_eq!(&tail[4..], [9, 9, 9, 9].as_slice());
        assert_eq!(
            writer.write(126, &[1, 2, 3, 4]).err(),
            Some(Failure::OutOfBounds)
        );
        // A claim beyond the section cannot be mapped at all.
        assert_eq!(
            Writer::open(&name, u64::from(u32::MAX) * 4).err(),
            Some(Failure::Unavailable),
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
        unsafe {
            std::ptr::copy_nonoverlapping(slots.as_ptr(), view.cast_mut().cast(), pool as usize)
        };
        let opened = View::open(&name, pool).unwrap();
        assert_eq!(opened.copy(4096, 4096).unwrap(), slots[4096..8192]);
        assert_eq!(opened.copy(8192, 4096).unwrap(), slots[8192..]);
        assert_eq!(opened.copy(8192, 8192).err(), Some(Failure::OutOfBounds));
        assert_eq!(opened.copy(u64::MAX, 1).err(), Some(Failure::OutOfBounds));
        assert_eq!(opened.copy(0, 0).err(), Some(Failure::OutOfBounds));
        // A peer claiming a different pool size than the worker mapped is refused
        // in both directions, exactly as the retired copier did.
        assert_eq!(
            View::open(&name, pool + 1).err(),
            Some(Failure::Unavailable)
        );
        assert_eq!(
            View::open(&name, pool - 4096).err(),
            Some(Failure::Unavailable)
        );
        drop(opened);
        unsafe {
            UnmapViewOfFile(view.cast());
            CloseHandle(handle);
        }
    }
}
