use std::io::Cursor;

pub const MAX_AVATAR_BYTES: usize = 5 * 1024 * 1024;
pub const MAX_UPLOAD_BYTES: usize = 900 * 1024;
pub const MAX_UPLOAD_DIMENSION: u32 = 512;
pub const AVATAR_PIXEL_SIZE: u32 = 192;

#[derive(Debug, Clone)]
pub struct PendingAvatar {
    pub bytes: Vec<u8>,
    pub mime: &'static str,
    pub name: &'static str,
}

#[derive(Debug, Clone)]
pub struct PreparedAvatar {
    pub pending: PendingAvatar,
    pub rgba: Vec<u8>,
}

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

pub fn decode_circular_avatar(bytes: &[u8]) -> Option<Vec<u8>> {
    let img = image::load_from_memory(bytes).ok()?;
    Some(circular_avatar_from_image(&img))
}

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

pub fn prepare_picked_avatar(bytes: Vec<u8>) -> Result<PreparedAvatar, String> {
    let (mime, name) = validate_avatar(&bytes)?;
    let img = image::load_from_memory(&bytes)
        .map_err(|_| crate::i18n::t("avatar.failed_to_read_image_please_select_another_file").to_string())?;
    let rgba = circular_avatar_from_image(&img);
    let pending = prepare_avatar_for_upload(bytes, &img, mime, name)?;

    Ok(PreparedAvatar { pending, rgba })
}
