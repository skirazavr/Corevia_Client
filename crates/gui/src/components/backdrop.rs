//! Full-window radial backdrop with Bayer 4×4 ordered dithering and theme cross-fading.
//!
//! Precomputes 256×256 RGBA radial gradient textures once per theme (`DARK_STOPS` and
//! `LIGHT_STOPS`) using `LazyLock`, applies subtle ordered dithering to prevent 8-bit
//! banding, and overlays a vertical linear veil blended by `crate::theme::light_blend`.

use crate::theme::{faded, light_blend, mix, raw_rgb, raw_rgba};
use corevia_core::season::active_season;
use iced::widget::{container, image, space, stack};
use iced::{gradient, Background, Color, ContentFit, Element, Gradient, Length, Radians};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};
use std::sync::LazyLock;

/// Dark theme radial gradient color stops `(offset, 0xRRGGBB)` — warm charcoal with subtle terracotta glow.
const DARK_STOPS: [(f32, u32); 4] = [
    (0.00, 0x261713),
    (0.30, 0x1c1412),
    (0.65, 0x151110),
    (1.00, 0x0f0d0c),
];

/// Light theme radial gradient color stops `(offset, 0xRRGGBB)` — warm alabaster with soft terracotta tint.
const LIGHT_STOPS: [(f32, u32); 4] = [
    (0.00, 0xfdf4ef),
    (0.32, 0xfaf3ee),
    (0.68, 0xf4eae3),
    (1.00, 0xede0d7),
];

/// Square pixel dimension of the cached radial gradient texture.
const TEX_SIZE: u32 = 256;

/// Normalized 4×4 Bayer threshold matrix used to dither 8-bit color channels.
const BAYER4: [f32; 16] = [
    0.0 / 16.0,
    8.0 / 16.0,
    2.0 / 16.0,
    10.0 / 16.0,
    12.0 / 16.0,
    4.0 / 16.0,
    14.0 / 16.0,
    6.0 / 16.0,
    3.0 / 16.0,
    11.0 / 16.0,
    1.0 / 16.0,
    9.0 / 16.0,
    15.0 / 16.0,
    7.0 / 16.0,
    13.0 / 16.0,
    5.0 / 16.0,
];

/// Samples a piecewise-linear color ramp `stops` at normalized radial distance `t` (`0.0..=1.0`).
fn color_at(stops: &[(f32, u32)], t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    for pair in stops.windows(2) {
        let (a_at, a) = pair[0];
        let (b_at, b) = pair[1];

        if t <= b_at {
            let k = (t - a_at) / (b_at - a_at);
            return mix(raw_rgb(a), raw_rgb(b), k);
        }
    }

    raw_rgb(stops[stops.len() - 1].1)
}

/// Rasterizes a `TEX_SIZE × TEX_SIZE` RGBA radial gradient image with Bayer 4×4 dithering.
/// Uses translucent alpha on Windows/macOS so native DWM Acrylic / macOS glass shines through.
fn build_radial_tex(stops: &[(f32, u32)]) -> image::Handle {
    let mut pixels = vec![0u8; (TEX_SIZE * TEX_SIZE * 4) as usize];
    let half = TEX_SIZE as f32 * 0.5;
    let norm = 1.0_f32.hypot(9.0 / 16.0);
    let tex_alpha: u8 = 255;

    for y in 0..TEX_SIZE {
        let v = (y as f32 + 0.5 - half) / half;
        for x in 0..TEX_SIZE {
            let u = (x as f32 + 0.5 - half) / half;
            let t = (u.hypot(v) / norm).clamp(0.0, 1.0);
            let c = color_at(stops, t);
            let dither = (BAYER4[((y & 3) * 4 + (x & 3)) as usize] - 0.5) / 255.0;

            let idx = ((y * TEX_SIZE + x) * 4) as usize;
            pixels[idx] = ((c.r + dither).clamp(0.0, 1.0) * 255.0).round() as u8;
            pixels[idx + 1] = ((c.g + dither).clamp(0.0, 1.0) * 255.0).round() as u8;
            pixels[idx + 2] = ((c.b + dither).clamp(0.0, 1.0) * 255.0).round() as u8;
            pixels[idx + 3] = tex_alpha;
        }
    }

    image::Handle::from_rgba(TEX_SIZE, TEX_SIZE, pixels)
}

/// Cached dark-mode radial backdrop texture.
static RADIAL_TEX_DARK: LazyLock<image::Handle> = LazyLock::new(|| build_radial_tex(&DARK_STOPS));
/// Cached light-mode radial backdrop texture.
static RADIAL_TEX_LIGHT: LazyLock<image::Handle> = LazyLock::new(|| build_radial_tex(&LIGHT_STOPS));

/// Renders the root window backdrop, cross-fading dark and light radial textures
/// according to `light_blend` beneath a subtle vertical depth veil.
pub fn view<'a, Message: 'a>() -> Element<'a, Message> {
    let blend = light_blend();

    let stop0 = mix(raw_rgba(0x0f0d0c00), raw_rgba(0xede0d700), blend);
    let stop1 = mix(raw_rgba(0x0f0d0c18), raw_rgba(0xede0d70c), blend);
    let stop2 = mix(raw_rgba(0x0f0d0c66), raw_rgba(0xe5d6cb2c), blend);

    let veil = container(space())
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Gradient(Gradient::Linear(
                gradient::Linear::new(Radians(FRAC_PI_2))
                    .add_stop(0.0, stop0)
                    .add_stop(0.48, stop1)
                    .add_stop(1.0, stop2),
            ))),
            ..container::Style::default()
        });

    let mut layers: Vec<Element<'a, Message>> = Vec::with_capacity(3);
    if blend <= 0.001 {
        layers.push(
            image(RADIAL_TEX_DARK.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(ContentFit::Cover)
                .into(),
        );
    } else if blend >= 0.999 {
        layers.push(
            image(RADIAL_TEX_LIGHT.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(ContentFit::Cover)
                .into(),
        );
    } else {
        layers.push(
            image(RADIAL_TEX_DARK.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(ContentFit::Cover)
                .into(),
        );
        layers.push(
            image(RADIAL_TEX_LIGHT.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(ContentFit::Cover)
                .opacity(blend)
                .into(),
        );
    }
    layers.push(veil.into());

    // Ambient seasonal northern-lights / mist wash across the upper window
    if let Some((left_hex, right_hex)) = active_season().backdrop_tint_hexes() {
        let strength = if blend > 0.5 { 0.10 } else { 0.13 };
        let c_left = faded(raw_rgb(left_hex), strength);
        let c_right = faded(raw_rgb(right_hex), strength * 0.85);
        let c_clear = Color::TRANSPARENT;

        let seasonal_wash_a = container(space())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Gradient(Gradient::Linear(
                    gradient::Linear::new(Radians(FRAC_PI_4 * 3.0))
                        .add_stop(0.0, c_left)
                        .add_stop(0.55, c_clear),
                ))),
                ..container::Style::default()
            });
        let seasonal_wash_b = container(space())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Gradient(Gradient::Linear(
                    gradient::Linear::new(Radians(FRAC_PI_4))
                        .add_stop(0.0, c_right)
                        .add_stop(0.55, c_clear),
                ))),
                ..container::Style::default()
            });
        layers.push(seasonal_wash_a.into());
        layers.push(seasonal_wash_b.into());
    }

    stack(layers).width(Length::Fill).height(Length::Fill).into()
}
