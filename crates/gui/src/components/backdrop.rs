use crate::theme::{light_blend, mix, raw_rgb, raw_rgba};
use iced::widget::{container, image, space, stack};
use iced::{gradient, Background, Color, ContentFit, Element, Gradient, Length, Radians};
use std::f32::consts::FRAC_PI_2;
use std::sync::LazyLock;

const DARK_STOPS: [(f32, u32); 4] = [
    (0.00, 0x102a2e),
    (0.30, 0x0f1d24),
    (0.65, 0x0d151c),
    (1.00, 0x0a0f15),
];

const LIGHT_STOPS: [(f32, u32); 4] = [
    (0.00, 0xedf8f6),
    (0.32, 0xf2f7f8),
    (0.68, 0xebf1f5),
    (1.00, 0xe2eaf0),
];

const TEX_SIZE: u32 = 256;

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

fn build_radial_tex(stops: &[(f32, u32)]) -> image::Handle {
    let mut pixels = vec![0u8; (TEX_SIZE * TEX_SIZE * 4) as usize];
    let half = TEX_SIZE as f32 * 0.5;
    let norm = 1.0_f32.hypot(9.0 / 16.0);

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
            pixels[idx + 3] = 255;
        }
    }

    image::Handle::from_rgba(TEX_SIZE, TEX_SIZE, pixels)
}

static RADIAL_TEX_DARK: LazyLock<image::Handle> = LazyLock::new(|| build_radial_tex(&DARK_STOPS));
static RADIAL_TEX_LIGHT: LazyLock<image::Handle> = LazyLock::new(|| build_radial_tex(&LIGHT_STOPS));

pub fn view<'a, Message: 'a>() -> Element<'a, Message> {
    let blend = light_blend();

    let stop0 = mix(raw_rgba(0x0a0f1500), raw_rgba(0xe2eaf000), blend);
    let stop1 = mix(raw_rgba(0x0a0f1518), raw_rgba(0xe2eaf00c), blend);
    let stop2 = mix(raw_rgba(0x0a0f1566), raw_rgba(0xdce5ee2c), blend);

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

    stack(layers).width(Length::Fill).height(Length::Fill).into()
}
