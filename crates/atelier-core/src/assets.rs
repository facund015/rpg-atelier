use image::imageops::FilterType;
use image::ImageFormat;
use std::io::Cursor;
use thiserror::Error;

pub const MAX_MAP_DIMENSION: u32 = 4096;

#[derive(Debug, Error)]
pub enum AssetError {
    #[error("failed to read image file: {0}")]
    Io(#[from] std::io::Error),
    #[error("unsupported or corrupt image data: {0}")]
    Decode(String),
    #[error("failed to encode normalized image: {0}")]
    Encode(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedImage {
    pub hash: String,
    pub mime: String,
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

/// Validates PNG/JPEG/WebP bytes, downscales oversized maps above `MAX_MAP_DIMENSION`, and computes BLAKE3 hash.
pub fn prepare_map_image(raw_bytes: &[u8]) -> Result<PreparedImage, AssetError> {
    let format =
        image::guess_format(raw_bytes).map_err(|e| AssetError::Decode(e.to_string()))?;
    let mime = match format {
        ImageFormat::Png => "image/png",
        ImageFormat::Jpeg => "image/jpeg",
        ImageFormat::WebP => "image/webp",
        other => {
            return Err(AssetError::Decode(format!(
                "unsupported image format: {other:?}"
            )));
        }
    };

    let img = image::load_from_memory_with_format(raw_bytes, format)
        .map_err(|e| AssetError::Decode(e.to_string()))?;
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return Err(AssetError::Decode("image has zero dimensions".into()));
    }

    if w <= MAX_MAP_DIMENSION && h <= MAX_MAP_DIMENSION {
        let hash = blake3::hash(raw_bytes).to_hex().to_string();
        return Ok(PreparedImage {
            hash,
            mime: mime.to_string(),
            width: w,
            height: h,
            data: raw_bytes.to_vec(),
        });
    }

    let resized = img.resize(MAX_MAP_DIMENSION, MAX_MAP_DIMENSION, FilterType::Triangle);
    let mut encoded = Vec::new();
    resized
        .write_to(&mut Cursor::new(&mut encoded), ImageFormat::Png)
        .map_err(|e| AssetError::Encode(e.to_string()))?;
    let hash = blake3::hash(&encoded).to_hex().to_string();

    Ok(PreparedImage {
        hash,
        mime: String::from("image/png"),
        width: resized.width(),
        height: resized.height(),
        data: encoded,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};

    #[test]
    fn prepares_valid_png_with_blake3_hash() {
        let buf: ImageBuffer<Rgba<u8>, Vec<u8>> =
            ImageBuffer::from_pixel(16, 12, Rgba([10, 20, 30, 255]));
        let mut png_bytes = Vec::new();
        buf.write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
            .unwrap();

        let prepared = prepare_map_image(&png_bytes).unwrap();
        assert_eq!(prepared.width, 16);
        assert_eq!(prepared.height, 12);
        assert_eq!(prepared.mime, "image/png");
        assert_eq!(prepared.hash, blake3::hash(&png_bytes).to_hex().to_string());
    }

    #[test]
    fn rejects_corrupt_image_bytes() {
        let err = prepare_map_image(b"not an image at all").unwrap_err();
        assert!(matches!(err, AssetError::Decode(_)));
    }
}
