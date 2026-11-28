use image::imageops::FilterType;
use image::{ImageFormat, ImageReader, Limits};
use std::io::Cursor;
use thiserror::Error;

pub const MAX_MAP_DIMENSION: u32 = 8192;
pub const MAX_TOKEN_IMAGE_DIMENSION: u32 = 512;
pub const MAX_SOURCE_MAP_DIMENSION: u32 = 32_768;
pub const MAX_SOURCE_MAP_ALLOC_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// Decodes PNG/JPEG/WebP map bytes with raised source limits for large battlemaps.
pub fn decode_map_dynamic_image_with_format(
    raw_bytes: &[u8],
    format: ImageFormat,
) -> Result<image::DynamicImage, AssetError> {
    let mut reader = ImageReader::with_format(Cursor::new(raw_bytes), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SOURCE_MAP_DIMENSION);
    limits.max_image_height = Some(MAX_SOURCE_MAP_DIMENSION);
    limits.max_alloc = Some(MAX_SOURCE_MAP_ALLOC_BYTES);
    reader.limits(limits);
    reader
        .decode()
        .map_err(|e| AssetError::Decode(e.to_string()))
}

/// Guesses image format and decodes PNG/JPEG/WebP map bytes with raised source limits.
pub fn decode_map_dynamic_image(raw_bytes: &[u8]) -> Result<image::DynamicImage, AssetError> {
    let format =
        image::guess_format(raw_bytes).map_err(|e| AssetError::Decode(e.to_string()))?;
    decode_map_dynamic_image_with_format(raw_bytes, format)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapPrepareStage {
    Decoding,
    Resizing,
    Encoding,
}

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

pub struct PreparedMapWithImage {
    pub prepared: PreparedImage,
    pub image: image::DynamicImage,
}

/// Validates PNG/JPEG/WebP bytes, downscales oversized maps above `MAX_MAP_DIMENSION`,
/// computes BLAKE3 hash, reports preparation stages, and returns both encoded storage bytes and the decoded `DynamicImage`.
pub fn prepare_map_image_with_decoded_progress(
    raw_bytes: &[u8],
    mut on_stage: impl FnMut(MapPrepareStage),
) -> Result<PreparedMapWithImage, AssetError> {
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

    on_stage(MapPrepareStage::Decoding);
    let img = decode_map_dynamic_image_with_format(raw_bytes, format)?;
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return Err(AssetError::Decode("image has zero dimensions".into()));
    }

    if w <= MAX_MAP_DIMENSION && h <= MAX_MAP_DIMENSION {
        let hash = blake3::hash(raw_bytes).to_hex().to_string();
        return Ok(PreparedMapWithImage {
            prepared: PreparedImage {
                hash,
                mime: mime.to_string(),
                width: w,
                height: h,
                data: raw_bytes.to_vec(),
            },
            image: img,
        });
    }

    on_stage(MapPrepareStage::Resizing);
    let img = match img {
        image::DynamicImage::ImageRgb16(_) | image::DynamicImage::ImageRgb32F(_) => {
            image::DynamicImage::ImageRgb8(img.to_rgb8())
        }
        image::DynamicImage::ImageRgba16(_)
        | image::DynamicImage::ImageLuma16(_)
        | image::DynamicImage::ImageLumaA16(_)
        | image::DynamicImage::ImageRgba32F(_) => image::DynamicImage::ImageRgba8(img.to_rgba8()),
        other => other,
    };
    let resized = img.resize(MAX_MAP_DIMENSION, MAX_MAP_DIMENSION, FilterType::Triangle);

    on_stage(MapPrepareStage::Encoding);
    let mut encoded = Vec::new();
    let encoded_mime = if format == ImageFormat::Jpeg {
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut encoded, 88);
        image::DynamicImage::ImageRgb8(resized.to_rgb8())
            .write_with_encoder(encoder)
            .map_err(|e| AssetError::Encode(e.to_string()))?;
        String::from("image/jpeg")
    } else {
        let encoder = image::codecs::png::PngEncoder::new_with_quality(
            &mut encoded,
            image::codecs::png::CompressionType::Fast,
            image::codecs::png::FilterType::Sub,
        );
        resized
            .write_with_encoder(encoder)
            .map_err(|e| AssetError::Encode(e.to_string()))?;
        String::from("image/png")
    };
    let hash = blake3::hash(&encoded).to_hex().to_string();

    Ok(PreparedMapWithImage {
        prepared: PreparedImage {
            hash,
            mime: encoded_mime,
            width: resized.width(),
            height: resized.height(),
            data: encoded,
        },
        image: resized,
    })
}

/// Validates PNG/JPEG/WebP bytes, downscales oversized maps above `MAX_MAP_DIMENSION`,
/// computes BLAKE3 hash, and returns both encoded storage bytes and the decoded `DynamicImage`.
pub fn prepare_map_image_with_decoded(raw_bytes: &[u8]) -> Result<PreparedMapWithImage, AssetError> {
    prepare_map_image_with_decoded_progress(raw_bytes, |_| {})
}

/// Validates PNG/JPEG/WebP bytes, downscales oversized maps above `MAX_MAP_DIMENSION`, and computes BLAKE3 hash.
pub fn prepare_map_image(raw_bytes: &[u8]) -> Result<PreparedImage, AssetError> {
    prepare_map_image_with_decoded(raw_bytes).map(|item| item.prepared)
}

/// Validates PNG/JPEG/WebP bytes for a token portrait, center-crops to square,
/// downscales above `MAX_TOKEN_IMAGE_DIMENSION`, and computes a BLAKE3 hash.
pub fn prepare_token_image(raw_bytes: &[u8]) -> Result<PreparedImage, AssetError> {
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
    let img = decode_map_dynamic_image_with_format(raw_bytes, format)?;
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return Err(AssetError::Decode("image has zero dimensions".into()));
    }
    if w == h && w <= MAX_TOKEN_IMAGE_DIMENSION {
        let hash = blake3::hash(raw_bytes).to_hex().to_string();
        return Ok(PreparedImage {
            hash,
            mime: mime.to_string(),
            width: w,
            height: h,
            data: raw_bytes.to_vec(),
        });
    }

    let side = w.min(h);
    let x = (w - side) / 2;
    let y = (h - side) / 2;
    let mut normalized = image::DynamicImage::ImageRgba8(img.to_rgba8()).crop_imm(x, y, side, side);
    if side > MAX_TOKEN_IMAGE_DIMENSION {
        normalized = normalized.resize_exact(
            MAX_TOKEN_IMAGE_DIMENSION,
            MAX_TOKEN_IMAGE_DIMENSION,
            FilterType::Triangle,
        );
    }

    let mut encoded = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new_with_quality(
        &mut encoded,
        image::codecs::png::CompressionType::Fast,
        image::codecs::png::FilterType::Sub,
    );
    normalized
        .write_with_encoder(encoder)
        .map_err(|e| AssetError::Encode(e.to_string()))?;
    let hash = blake3::hash(&encoded).to_hex().to_string();
    Ok(PreparedImage {
        hash,
        mime: String::from("image/png"),
        width: normalized.width(),
        height: normalized.height(),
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
    fn prepare_map_image_with_decoded_preserves_image_and_resizes_oversized() {
        let small: ImageBuffer<Rgba<u8>, Vec<u8>> =
            ImageBuffer::from_pixel(24, 18, Rgba([40, 80, 120, 255]));
        let mut small_png = Vec::new();
        small
            .write_to(&mut Cursor::new(&mut small_png), ImageFormat::Png)
            .unwrap();
        let small_out = prepare_map_image_with_decoded(&small_png).unwrap();
        assert_eq!(small_out.prepared.width, 24);
        assert_eq!(small_out.prepared.height, 18);
        assert_eq!(small_out.image.width(), 24);
        assert_eq!(small_out.image.height(), 18);

        let mid: ImageBuffer<Rgba<u8>, Vec<u8>> =
            ImageBuffer::from_pixel(4100, 8, Rgba([90, 120, 150, 255]));
        let mut mid_png = Vec::new();
        mid.write_to(&mut Cursor::new(&mut mid_png), ImageFormat::Png)
            .unwrap();
        let mid_out = prepare_map_image_with_decoded(&mid_png).unwrap();
        assert_eq!(mid_out.prepared.width, 4100);
        assert_eq!(mid_out.prepared.height, 8);

        let wide: ImageBuffer<Rgba<u8>, Vec<u8>> =
            ImageBuffer::from_pixel(MAX_MAP_DIMENSION + 100, 8, Rgba([90, 120, 150, 255]));
        let mut wide_png = Vec::new();
        wide.write_to(&mut Cursor::new(&mut wide_png), ImageFormat::Png)
            .unwrap();
        let wide_out = prepare_map_image_with_decoded(&wide_png).unwrap();
        assert_eq!(wide_out.prepared.width, MAX_MAP_DIMENSION);
        assert!(wide_out.prepared.height <= MAX_MAP_DIMENSION);
        assert_eq!(wide_out.image.width(), wide_out.prepared.width);
        assert_eq!(wide_out.image.height(), wide_out.prepared.height);
        assert_eq!(wide_out.prepared.mime, "image/png");
        let redecoded = decode_map_dynamic_image(&wide_out.prepared.data).unwrap();
        assert_eq!(redecoded.width(), wide_out.prepared.width);
        assert_eq!(redecoded.height(), wide_out.prepared.height);
    }

    #[test]
    fn prepare_map_image_with_decoded_progress_reports_stages_and_keeps_oversized_jpeg() {
        let wide = image::DynamicImage::ImageRgb8(ImageBuffer::from_pixel(
            MAX_MAP_DIMENSION + 100,
            16,
            image::Rgb([110, 140, 170]),
        ));
        let mut wide_jpeg = Vec::new();
        wide.write_to(&mut Cursor::new(&mut wide_jpeg), ImageFormat::Jpeg)
            .unwrap();

        let mut stages = Vec::new();
        let out = prepare_map_image_with_decoded_progress(&wide_jpeg, |stage| {
            stages.push(stage);
        })
        .unwrap();

        assert_eq!(
            stages,
            vec![
                MapPrepareStage::Decoding,
                MapPrepareStage::Resizing,
                MapPrepareStage::Encoding,
            ]
        );
        assert_eq!(out.prepared.mime, "image/jpeg");
        assert_eq!(out.prepared.width, MAX_MAP_DIMENSION);
        assert!(out.prepared.height <= MAX_MAP_DIMENSION);
        let redecoded = decode_map_dynamic_image(&out.prepared.data).unwrap();
        assert_eq!(redecoded.width(), out.prepared.width);
        assert_eq!(redecoded.height(), out.prepared.height);
    }

    #[test]
    fn rejects_corrupt_image_bytes() {
        let err = prepare_map_image(b"not an image at all").unwrap_err();
        assert!(matches!(err, AssetError::Decode(_)));
    }

    #[test]
    fn prepare_token_image_center_crops_downscales_and_rejects_corrupt() {
        let rect: ImageBuffer<Rgba<u8>, Vec<u8>> =
            ImageBuffer::from_pixel(64, 32, Rgba([200, 40, 40, 255]));
        let mut rect_png = Vec::new();
        rect.write_to(&mut Cursor::new(&mut rect_png), ImageFormat::Png)
            .unwrap();
        let cropped = prepare_token_image(&rect_png).unwrap();
        assert_eq!(cropped.width, 32);
        assert_eq!(cropped.height, 32);
        assert_eq!(cropped.mime, "image/png");

        let large: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_pixel(
            MAX_TOKEN_IMAGE_DIMENSION + 128,
            MAX_TOKEN_IMAGE_DIMENSION + 64,
            Rgba([40, 140, 220, 255]),
        );
        let mut large_png = Vec::new();
        large
            .write_to(&mut Cursor::new(&mut large_png), ImageFormat::Png)
            .unwrap();
        let scaled = prepare_token_image(&large_png).unwrap();
        assert_eq!(scaled.width, MAX_TOKEN_IMAGE_DIMENSION);
        assert_eq!(scaled.height, MAX_TOKEN_IMAGE_DIMENSION);
        let decoded = decode_map_dynamic_image(&scaled.data).unwrap();
        assert_eq!(decoded.width(), MAX_TOKEN_IMAGE_DIMENSION);
        assert_eq!(decoded.height(), MAX_TOKEN_IMAGE_DIMENSION);

        assert!(matches!(
            prepare_token_image(b"not valid"),
            Err(AssetError::Decode(_))
        ));
    }
}
