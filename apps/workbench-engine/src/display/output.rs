//! Delivery framing: crop the square generated stage to the selected ratio
//! without stretching the portrait. Pure pixel geometry shared by the native
//! output window, standby painter and OBS encoder.
use serde::{Deserialize, Serialize};

/// Operator-facing stage/output aspect ratio. `Landscape` fits computer/TV
/// displays (16:9); `Portrait` fits phones (9:16).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutputRatio {
    #[default]
    Landscape,
    Portrait,
}

impl OutputRatio {
    pub fn label(self) -> &'static str {
        match self {
            Self::Landscape => "16:9",
            Self::Portrait => "9:16",
        }
    }

    pub fn toggled(self) -> Self {
        match self {
            Self::Landscape => Self::Portrait,
            Self::Portrait => Self::Landscape,
        }
    }
}

/// Source frame geometry plus the centered crop delivered to windows and OBS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutputGeometry {
    source_width: u32,
    source_height: u32,
    width: u32,
    height: u32,
    offset_x: u32,
    offset_y: u32,
}

impl OutputGeometry {
    pub fn identity(width: u32, height: u32) -> Option<Self> {
        (width > 0 && height > 0).then_some(Self {
            source_width: width,
            source_height: height,
            width,
            height,
            offset_x: 0,
            offset_y: 0,
        })
    }

    /// Largest even output rectangle with the requested ratio contained in the
    /// source. Generated frames are square, so this is a pure crop (no scaling).
    pub fn for_frame(source_width: u32, source_height: u32, ratio: OutputRatio) -> Option<Self> {
        if source_width == 0 || source_height == 0 {
            return None;
        }
        let (num, den): (u64, u64) = match ratio {
            OutputRatio::Landscape => (16, 9),
            OutputRatio::Portrait => (9, 16),
        };
        let source_width_64 = u64::from(source_width);
        let source_height_64 = u64::from(source_height);
        let width_from_height = source_height_64 * num / den;
        let (width, height) = if width_from_height <= source_width_64 {
            (width_from_height, source_height_64)
        } else {
            (source_width_64, source_width_64 * den / num)
        };
        let width = u32::try_from(width & !1).ok()?.max(2);
        let height = u32::try_from(height & !1).ok()?.max(2);
        if width > source_width
            || height > source_height
            || width * den as u32 != height * num as u32
        {
            return None;
        }
        let offset_x = (source_width - width) / 2;
        // The portrait composition places the face slightly below the canvas
        // centre (~55%); bias the vertical crop the same way so 16:9 delivery
        // keeps the forehead and chin balanced.
        let offset_y = ((source_height - height) * 3 / 5).min(source_height - height);
        Some(Self {
            source_width,
            source_height,
            width,
            height,
            offset_x,
            offset_y,
        })
    }

    pub fn source_size(self) -> (u32, u32) {
        (self.source_width, self.source_height)
    }

    pub fn output_size(self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn crop_origin(self) -> (u32, u32) {
        (self.offset_x, self.offset_y)
    }

    pub fn is_identity(self) -> bool {
        self.source_width == self.width
            && self.source_height == self.height
            && self.offset_x == 0
            && self.offset_y == 0
    }

    fn source_pixels(self) -> Option<usize> {
        (self.source_width as usize).checked_mul(self.source_height as usize)
    }

    fn output_pixels(self) -> Option<usize> {
        (self.width as usize).checked_mul(self.height as usize)
    }

    /// Convert one BGRA source frame into the window buffer (0x00RRGGBB).
    pub fn copy_bgra_to_window(self, screen: &mut [u32], pixels: &[u8]) -> bool {
        let (Some(source_pixels), Some(output_pixels)) =
            (self.source_pixels(), self.output_pixels())
        else {
            return false;
        };
        if screen.len() != output_pixels
            || pixels.len() != source_pixels.saturating_mul(4)
            || self.width == 0
            || self.height == 0
        {
            return false;
        }
        let source_width = self.source_width as usize;
        let width = self.width as usize;
        let height = self.height as usize;
        let offset_x = self.offset_x as usize;
        let offset_y = self.offset_y as usize;
        for row in 0..height {
            let source_start = ((offset_y + row) * source_width + offset_x) * 4;
            let target_start = row * width;
            for column in 0..width {
                let pixel = &pixels[source_start + column * 4..source_start + column * 4 + 4];
                screen[target_start + column] =
                    u32::from_le_bytes([pixel[0], pixel[1], pixel[2], 0]);
            }
        }
        true
    }

    /// Crop BGRA source pixels into an output-sized securely owned buffer.
    pub fn crop_bgra(self, pixels: &[u8]) -> Option<Vec<u8>> {
        let (Some(source_pixels), Some(output_pixels)) =
            (self.source_pixels(), self.output_pixels())
        else {
            return None;
        };
        if pixels.len() != source_pixels.checked_mul(4)? {
            return None;
        }
        let mut output = Vec::new();
        output
            .try_reserve_exact(output_pixels.checked_mul(4)?)
            .ok()?;
        let source_width = self.source_width as usize;
        let width = self.width as usize;
        let height = self.height as usize;
        let offset_x = self.offset_x as usize;
        let offset_y = self.offset_y as usize;
        for row in 0..height {
            let start = ((offset_y + row) * source_width + offset_x) * 4;
            output.extend_from_slice(&pixels[start..start + width * 4]);
        }
        Some(output)
    }

    /// Crop source u32 pixels (0x00RRGGBB) into an output-sized standby
    /// buffer. Returns false and clears the target when source is invalid.
    pub fn fill_pixels(self, screen: &mut [u32], source: Option<&[u32]>) -> bool {
        let Some(output_pixels) = self.output_pixels() else {
            return false;
        };
        if screen.len() != output_pixels {
            return false;
        }
        let Some(source) = source.filter(|source| Some(source.len()) == self.source_pixels())
        else {
            screen.fill(0);
            return false;
        };
        let source_width = self.source_width as usize;
        let width = self.width as usize;
        let height = self.height as usize;
        let offset_x = self.offset_x as usize;
        let offset_y = self.offset_y as usize;
        for row in 0..height {
            let start = (offset_y + row) * source_width + offset_x;
            screen[row * width..(row + 1) * width].copy_from_slice(&source[start..start + width]);
        }
        true
    }

    /// Crop source u32 pixels into BGRA bytes for the encoder.
    pub fn crop_u32_to_bgra(self, pixels: &[u32]) -> Option<Vec<u8>> {
        let (Some(source_pixels), Some(output_pixels)) =
            (self.source_pixels(), self.output_pixels())
        else {
            return None;
        };
        if pixels.len() != source_pixels {
            return None;
        }
        let mut output = Vec::new();
        output
            .try_reserve_exact(output_pixels.checked_mul(4)?)
            .ok()?;
        let source_width = self.source_width as usize;
        let width = self.width as usize;
        let height = self.height as usize;
        let offset_x = self.offset_x as usize;
        let offset_y = self.offset_y as usize;
        for row in 0..height {
            let start = (offset_y + row) * source_width + offset_x;
            for pixel in &pixels[start..start + width] {
                output.extend_from_slice(&pixel.to_le_bytes());
            }
        }
        Some(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bgra(width: usize, height: usize) -> Vec<u8> {
        let mut pixels = Vec::with_capacity(width * height * 4);
        for row in 0..height {
            for column in 0..width {
                pixels.extend_from_slice(&[
                    (column % 251) as u8,
                    (row % 251) as u8,
                    ((column + row) % 251) as u8,
                    0xff,
                ]);
            }
        }
        pixels
    }

    #[test]
    fn square_stage_crops_to_even_phone_and_tv_rectangles() {
        let landscape = OutputGeometry::for_frame(768, 768, OutputRatio::Landscape).unwrap();
        assert_eq!(landscape.output_size(), (768, 432));
        assert_eq!(landscape.crop_origin(), (0, 201));
        let portrait = OutputGeometry::for_frame(768, 768, OutputRatio::Portrait).unwrap();
        assert_eq!(portrait.output_size(), (432, 768));
        assert_eq!(portrait.crop_origin(), (168, 0));
        assert!(OutputGeometry::for_frame(0, 768, OutputRatio::Landscape).is_none());
        assert!(
            OutputGeometry::for_frame(768, 768, OutputRatio::Landscape)
                .unwrap()
                .width
                * 9
                == OutputGeometry::for_frame(768, 768, OutputRatio::Landscape)
                    .unwrap()
                    .height
                    * 16
        );
        assert!(
            OutputGeometry::for_frame(768, 768, OutputRatio::Portrait)
                .unwrap()
                .width
                * 16
                == OutputGeometry::for_frame(768, 768, OutputRatio::Portrait)
                    .unwrap()
                    .height
                    * 9
        );
    }

    #[test]
    fn landscape_crop_copies_the_middle_rows_without_stretching() {
        // A 16x16 source cannot satisfy the integer 16:9 even check after
        // flooring, so the geometry fails closed instead of stretching.
        assert!(OutputGeometry::for_frame(16, 16, OutputRatio::Landscape).is_none());
        let source = bgra(64, 64);
        let geometry = OutputGeometry::for_frame(64, 64, OutputRatio::Landscape).unwrap();
        assert_eq!(geometry.output_size(), (64, 36));
        let (offset_x, offset_y) = geometry.crop_origin();
        assert_eq!(offset_x, 0);
        let cropped = geometry.crop_bgra(&source).unwrap();
        assert_eq!(cropped.len(), 64 * 36 * 4);
        for row in 0..36 {
            let source_start = ((offset_y as usize + row) * 64) * 4;
            assert_eq!(
                &cropped[row * 64 * 4..(row + 1) * 64 * 4],
                &source[source_start..source_start + 64 * 4]
            );
        }
        let mut window = vec![0u32; 64 * 36];
        assert!(geometry.copy_bgra_to_window(&mut window, &source));
        let first = &source[(offset_y as usize) * 64 * 4..(offset_y as usize) * 64 * 4 + 4];
        assert_eq!(
            window[0],
            u32::from_le_bytes([first[0], first[1], first[2], 0])
        );
    }

    #[test]
    fn portrait_crop_keeps_full_height_and_centered_columns() {
        let source = bgra(64, 64);
        let geometry = OutputGeometry::for_frame(64, 64, OutputRatio::Portrait).unwrap();
        assert_eq!(geometry.output_size(), (36, 64));
        assert_eq!(geometry.crop_origin(), (14, 0));
        let cropped = geometry.crop_bgra(&source).unwrap();
        for row in 0..64 {
            let source_start = (row * 64 + 14) * 4;
            assert_eq!(
                &cropped[row * 36 * 4..(row + 1) * 36 * 4],
                &source[source_start..source_start + 36 * 4]
            );
        }
        let source_u32: Vec<u32> = source
            .chunks_exact(4)
            .map(|p| u32::from_le_bytes([p[0], p[1], p[2], 0]))
            .collect();
        let mut standby = vec![0u32; 36 * 64];
        assert!(geometry.fill_pixels(&mut standby, Some(&source_u32)));
        let bytes = geometry.crop_u32_to_bgra(&source_u32).unwrap();
        assert_eq!(bytes.len(), 36 * 64 * 4);
        for row in 0..64 {
            let source_start = (row * 64 + 14) * 4;
            for column in 0..36 {
                let byte_start = (row * 36 + column) * 4;
                let source_pixel = source_start + column * 4;
                // u32 stage pixels carry no alpha channel; RGB order is kept.
                assert_eq!(
                    &bytes[byte_start..byte_start + 3],
                    &source[source_pixel..source_pixel + 3]
                );
            }
            assert_eq!(
                &standby[row * 36..(row + 1) * 36],
                &source_u32[row * 64 + 14..row * 64 + 14 + 36]
            );
        }
        // A wrong-sized source must fail closed and clear the target.
        let mut cleared = vec![7u32; 36 * 64];
        assert!(!geometry.fill_pixels(&mut cleared, Some(&source_u32[1..])));
        assert!(cleared.iter().all(|pixel| *pixel == 0));
    }

    #[test]
    fn identity_geometry_is_available_for_tests_and_legacy_encoders() {
        let geometry = OutputGeometry::identity(64, 64).unwrap();
        assert!(geometry.is_identity());
        assert_eq!(geometry.source_size(), (64, 64));
        assert_eq!(geometry.output_size(), (64, 64));
        assert_eq!(geometry.crop_origin(), (0, 0));
        assert!(OutputGeometry::identity(0, 64).is_none());
    }

    #[test]
    fn ratio_roundtrip_and_toggle() {
        assert_eq!(OutputRatio::default(), OutputRatio::Landscape);
        assert_eq!(OutputRatio::Landscape.toggled(), OutputRatio::Portrait);
        assert_eq!(OutputRatio::Portrait.toggled(), OutputRatio::Landscape);
        assert_eq!(
            serde_json::to_string(&OutputRatio::Portrait).unwrap(),
            "\"portrait\""
        );
        assert_eq!(
            serde_json::from_str::<OutputRatio>("\"landscape\"").unwrap(),
            OutputRatio::Landscape
        );
        assert!(serde_json::from_str::<OutputRatio>("\"square\"").is_err());
    }
}
