//! Authenticated metadata is supplied by the worker owner; mapping access is read-only.
//! A named mapping is not an ACL/handle-broker certification.
use nai_contracts::{
    studio_media::{FrameRef, FrameRelease},
    studio_media_validation::{FrameLimits, validate_frame},
    workbench::WorkbenchError as Error,
};
use nai_media_core::frame_scheduler::Frame;
use nai_runtime_core::foundation::Operation;
use nai_shared_memory::View;
use sha2::{Digest, Sha256};

/// Read-only view of the pool the avatar worker publishes under one name.
///
/// Opens once per epoch and copies straight out of the mapping: no helper
/// process, no request round trip, no interpreter to locate.
fn open_pool(name: &str, bytes: u64) -> Result<View, Error> {
    View::open(name, bytes).map_err(|_| Error::IoFailed)
}

pub struct Ingress {
    epoch: u64,
    samples: u64,
    width: u32,
    height: u32,
    pool: Option<(String, String)>,
    count: u64,
    mapping: Option<View>,
}
impl Ingress {
    pub fn new(epoch: u64, samples: u64, width: u32, height: u32) -> Result<Self, Error> {
        if epoch == 0
            || !(1..=144000).contains(&samples)
            || ![width, height].iter().all(|n| (256..=1024).contains(n))
        {
            return Err(Error::InvalidArgument);
        }
        Ok(Self {
            epoch,
            samples,
            width,
            height,
            pool: None,
            count: 0,
            mapping: None,
        })
    }
    pub fn count(&self) -> u64 {
        self.count
    }
    fn validate(&self, frame: &FrameRef, name: &str) -> Result<(), Error> {
        let bytes = u64::from(self.width) * u64::from(self.height) * 4;
        let limits = FrameLimits {
            slots: 3,
            max_width: self.width,
            max_height: self.height,
            max_payload_bytes: bytes,
            max_sample_rate: 24000,
        };
        validate_frame(frame, limits).map_err(|_| Error::ProtocolError)?;
        if name.is_empty()
            || name.len() > 128
            || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            || frame.pool_id.len() != 32
            || !frame.pool_id.bytes().all(|c| c.is_ascii_hexdigit())
            || frame.epoch != self.epoch
            || frame.sequence != Some(self.count)
            || self.count >= (self.samples * 25).div_ceil(24000)
            || frame.source_sample != Some(self.count * 960)
            || frame.source_sample_rate != 24000
            || frame.pts_ns != Some(self.count * 40000000)
            || frame.width != self.width
            || frame.height != self.height
            || frame.payload_bytes != bytes
            || frame.content_sha256.len() != 32
            || frame.slot_index != Some((self.count % 3) as u32)
            || frame.slot_generation != self.count / 3 + 1
            || self
                .pool
                .as_ref()
                .is_some_and(|(pool, mapping)| pool != &frame.pool_id || mapping != name)
        {
            return Err(Error::ProtocolError);
        }
        Ok(())
    }
    fn own(
        &mut self,
        metadata: FrameRef,
        name: &str,
        pixels: Vec<u8>,
    ) -> Result<(Frame, FrameRelease), Error> {
        self.validate(&metadata, name)?;
        if pixels.len() as u64 != metadata.payload_bytes
            || Sha256::digest(&pixels).as_slice() != metadata.content_sha256
        {
            return Err(Error::ProtocolError);
        }
        let release = FrameRelease {
            pool_id: metadata.pool_id.clone(),
            epoch: self.epoch,
            sequence: metadata.sequence,
            slot_index: metadata.slot_index,
            slot_generation: metadata.slot_generation,
        };
        self.pool = Some((metadata.pool_id.clone(), name.to_owned()));
        self.count += 1;
        Ok((Frame { metadata, pixels }, release))
    }
    pub fn read(
        &mut self,
        metadata: FrameRef,
        name: &str,
        op: &Operation,
    ) -> Result<(Frame, FrameRelease), Error> {
        op.check()?;
        self.validate(&metadata, name)?;
        let payload = metadata.payload_bytes;
        if self.mapping.is_none() {
            self.mapping = Some(open_pool(name, payload * 3)?);
        }
        let offset = u64::from(metadata.slot_index.ok_or(Error::ProtocolError)?) * payload;
        let pixels = self
            .mapping
            .as_ref()
            .ok_or(Error::IoFailed)?
            .copy(offset, payload)
            .map_err(|_| Error::IoFailed)?;
        op.check()?;
        self.own(metadata, name, pixels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn frame() -> FrameRef {
        FrameRef {
            pool_id: "a".repeat(32),
            epoch: 7,
            sequence: Some(0),
            source_sample: Some(0),
            source_sample_rate: 24000,
            pts_ns: Some(0),
            width: 256,
            height: 256,
            stride_bytes: 1024,
            pixel_format: 1,
            slot_index: Some(0),
            slot_generation: 1,
            payload_bytes: 262144,
            content_sha256: Sha256::digest(vec![0; 262144]).to_vec(),
        }
    }
    #[test]
    fn wrong_epoch_sequence_mapping_and_slot_are_rejected() {
        let mut ingress = Ingress::new(7, 24000, 256, 256).unwrap();
        let original = frame();
        for mode in 0..4 {
            let mut f = original.clone();
            match mode {
                0 => f.epoch = 8,
                1 => f.sequence = Some(1),
                2 => f.slot_generation = 2,
                _ => f.source_sample = Some(960),
            };
            assert!(ingress.validate(&f, "wnsm_valid").is_err());
        }
        assert!(ingress.validate(&original, "Global\\other").is_err());
        ingress
            .own(original.clone(), "wnsm_valid", vec![0; 262144])
            .unwrap();
        assert!(ingress.validate(&original, "wnsm_valid").is_err());
    }
    #[test]
    fn changed_pixels_never_advance_or_release() {
        let mut ingress = Ingress::new(7, 24000, 256, 256).unwrap();
        assert!(ingress.own(frame(), "wnsm_valid", vec![1; 262144]).is_err());
        assert_eq!(ingress.count(), 0);
    }
    #[test]
    fn a_missing_pool_never_advances_the_ingress() {
        let op = Operation::model_task(1000).unwrap();
        let mut ingress = Ingress::new(7, 24000, 256, 256).unwrap();
        let name = format!("nai_absent_pool_{}", std::process::id());
        assert_eq!(
            ingress.read(frame(), &name, &op).err(),
            Some(Error::IoFailed)
        );
        assert_eq!(ingress.count(), 0);
    }
}
