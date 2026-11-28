//! User avatar validation, circular RGBA rendering, and upload optimization.
//!
//! Validates user-selected PNG/JPEG image files against size and magic-byte constraints,
//! generates anti-aliased circular RGBA previews at `AVATAR_PIXEL_SIZE` for the Iced GUI, and
//! transparently downscales/re-encodes oversized images so uploads stay within `MAX_UPLOAD_BYTES`.

use std::io::Cursor;

/// Maximum accepted raw input file size for avatar selection (`5 MiB`).
pub const MAX_AVATAR_BYTES: usize = 5 * 1024 * 1024;
/// Maximum payload size allowed for avatar multipart uploads (`900 KiB`).
pub const MAX_UPLOAD_BYTES: usize = 900 * 1024;
/// Maximum width or height (in pixels) used when resizing oversized avatar uploads.
pub const MAX_UPLOAD_DIMENSION: u32 = 512;
/// Width and height (in pixels) of the decoded circular RGBA avatar preview.
pub const AVATAR_PIXEL_SIZE: u32 = 192;

/// Encoded avatar payload ready to be uploaded via multipart form-data.
#[derive(Debug, Clone)]
pub struct PendingAvatar {
    /// Raw encoded PNG or JPEG bytes within `MAX_UPLOAD_BYTES`.
    pub bytes: Vec<u8>,
    /// MIME type of `bytes` (`"image/png"` or `"image/jpeg"`).
    pub mime: &'static str,
    /// Suggested filename for the multipart upload (`"avatar.png"` or `"avatar.jpg"`).
    pub name: &'static str,
}

/// Complete avatar preparation output combining the upload payload and circular UI preview.
#[derive(Debug, Clone)]
pub struct PreparedAvatar {
    /// Upload-ready image bytes and metadata.
    pub pending: PendingAvatar,
    /// Pre-masked `AVATAR_PIXEL_SIZE x AVATAR_PIXEL_SIZE` RGBA8 pixel buffer for immediate display.
    pub rgba: Vec<u8>,
}

/// Validates raw avatar file bytes and infers their MIME type and upload filename.
///
/// Rejects empty files, files exceeding `MAX_AVATAR_BYTES`, and files whose leading magic bytes
/// do not match PNG (`0x89 PNG`) or JPEG (`0xFF 0xD8 0xFF`). Returns localized error messages on
/// failure.
pub fn validate_avatar(bytes: &[u8]) -> Result<(&'static str, &'static str), String> {
    if bytes.is_empty() {
        return Err(crate::i18n::t("avatar.file_is_empty").to_string());
    }

    if bytes.len() > MAX_AVATAR_BYTES {
        return Err(crate::i18n::tf("avatar.file_is_too_large_mb_maximum_5_mb", &[&format!("{:.1}", bytes.len() as f64 / (1024.0 * 1024.0))]));
    }

    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        return Ok(("image/png", "avatar.png"));
    }

    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Ok(("image/jpeg", "avatar.jpg"));
    }

    Err(crate::i18n::tf(
        "avatar.invalid_file_format_choose_jpeg_or_png_size_kb",
        &[&(bytes.len() / 1024).to_string()],
    ))
}

/// Crops and resizes `img` to `AVATAR_PIXEL_SIZE` square and applies a 1-pixel anti-aliased
/// circular alpha mask, returning the raw RGBA8 byte buffer.
fn circular_avatar_from_image(img: &image::DynamicImage) -> Vec<u8> {
    let mut rgba = img
        .resize_to_fill(
            AVATAR_PIXEL_SIZE,
            AVATAR_PIXEL_SIZE,
            image::imageops::FilterType::Lanczos3,
        )
        .to_rgba8();

    let center = AVATAR_PIXEL_SIZE as f32 / 2.0;
    let radius = center - 0.5;

    for (x, y, pixel) in rgba.enumerate_pixels_mut() {
        let dx = x as f32 + 0.5 - center;
        let dy = y as f32 + 0.5 - center;
        let dist = dx.hypot(dy);
        let mask = (radius - dist).clamp(0.0, 1.0);
        pixel[3] = ((pixel[3] as f32) * mask).round() as u8;
    }

    rgba.into_raw()
}

/// Decodes raw image bytes fetched from the server into a circular RGBA8 preview buffer.
///
/// Returns `None` if `bytes` cannot be decoded by the `image` crate.
pub fn decode_circular_avatar(bytes: &[u8]) -> Option<Vec<u8>> {
    let img = image::load_from_memory(bytes).ok()?;
    Some(circular_avatar_from_image(&img))
}

/// Ensures the avatar payload fits within `MAX_UPLOAD_BYTES`.
///
/// Files already within the limit are returned unchanged. Larger images are resized to fit
/// `MAX_UPLOAD_DIMENSION`; PNGs are re-encoded as PNG first if small enough, otherwise converted
/// to RGB8 and encoded as JPEG at progressively lower quality (`90`, `82`, `72`).
fn prepare_avatar_for_upload(
    bytes: Vec<u8>,
    img: &image::DynamicImage,
    mime: &'static str,
    name: &'static str,
) -> Result<PendingAvatar, String> {
    if bytes.len() <= MAX_UPLOAD_BYTES {
        return Ok(PendingAvatar { bytes, mime, name });
    }

    let resized = img.resize(
        MAX_UPLOAD_DIMENSION,
        MAX_UPLOAD_DIMENSION,
        image::imageops::FilterType::Lanczos3,
    );

    if mime == "image/png" {
        let mut png_out = Vec::new();
        if resized
            .write_to(&mut Cursor::new(&mut png_out), image::ImageFormat::Png)
            .is_ok()
            && png_out.len() <= MAX_UPLOAD_BYTES
        {
            return Ok(PendingAvatar {
                bytes: png_out,
                mime: "image/png",
                name: "avatar.png",
            });
        }
    }

    let rgb = image::DynamicImage::ImageRgb8(resized.to_rgb8());

    for quality in [90u8, 82, 72] {
        let mut jpg_out = Vec::new();
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg_out, quality);

        if rgb.write_with_encoder(encoder).is_ok() && jpg_out.len() <= MAX_UPLOAD_BYTES {
            return Ok(PendingAvatar {
                bytes: jpg_out,
                mime: "image/jpeg",
                name: "avatar.jpg",
            });
        }
    }

    Err(crate::i18n::t("avatar.failed_to_optimize_image_for_upload").to_string())
}

/// Validates, decodes, masks, and optimizes a user-picked avatar image file.
///
/// Combines `validate_avatar`, image decoding, circular RGBA preview generation, and upload-size
/// optimization into a single `PreparedAvatar` result.
pub fn prepare_picked_avatar(bytes: Vec<u8>) -> Result<PreparedAvatar, String> {
    let (mime, name) = validate_avatar(&bytes)?;
    let img = image::load_from_memory(&bytes)
        .map_err(|_| crate::i18n::t("avatar.failed_to_read_image_please_select_another_file").to_string())?;
    let rgba = circular_avatar_from_image(&img);
    let pending = prepare_avatar_for_upload(bytes, &img, mime, name)?;

    Ok(PreparedAvatar { pending, rgba })
}
