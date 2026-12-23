//! Cursor-following GPU WGSL Spotlight border sheen for interactive cards.
//!
//! Renders a subtle radial highlight along a card's `1.2 px` rounded border perimeter
//! centered on the user's live mouse cursor, tinted with the active seasonal accent color.

use crate::theme::{cursor_pos, is_light, ripple_state, seasonal_accent_color};
use iced::mouse;
use iced::widget::shader::{self, Pipeline, Primitive, Viewport};
use iced::wgpu;
use iced::{Element, Length, Rectangle};

const SPOTLIGHT_WGSL: &str = r#"
struct Uniforms {
    rect: vec4<f32>,   // (x, y, w, h) in physical pixels
    cursor: vec4<f32>, // (cx, cy, radius_px, alpha)
    color: vec4<f32>,  // (r, g, b, spotlight_radius)
    ripple: vec4<f32>, // (rx, ry, age_0_1, max_radius)
};

@group(0) @binding(0) var<uniform> u: Uniforms;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> VsOut {
    var out: VsOut;
    let x = f32((idx & 1u) << 2u) - 1.0;
    let y = f32((idx & 2u) << 1u) - 1.0;
    out.pos = vec4<f32>(x, y, 0.0, 1.0);
    return out;
}

fn sd_rounded_box(p: vec2<f32>, half_size: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - half_size + vec2<f32>(r, r);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0, 0.0))) - r;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let half_size = u.rect.zw * 0.5;
    let center = u.rect.xy + half_size;
    let d = sd_rounded_box(in.pos.xy - center, half_size, u.cursor.z);
    if (d > 1.0) {
        discard;
    }

    let dist_mouse = length(in.pos.xy - u.cursor.xy);
    let spot = exp(-dist_mouse * dist_mouse / (u.color.w * u.color.w));

    // Crisp 1.4px border ring + ultra-soft 5.5% interior glass sheen
    let border_mask = clamp(1.35 - abs(d + 0.6), 0.0, 1.0);
    let interior_sheen = clamp(-d * 0.15, 0.0, 1.0) * 0.055;
    var a = (border_mask * 0.62 + interior_sheen) * spot * u.cursor.w;

    // GPU expanding light ripple from click origin
    let age = u.ripple.z;
    if (age >= 0.0 && age < 1.0) {
        let eased = 1.0 - pow(1.0 - age, 3.0);
        let wave_r = eased * u.ripple.w;
        let dist_click = length(in.pos.xy - u.ripple.xy);
        let ring = exp(-pow((dist_click - wave_r) / 26.0, 2.0));
        let fill = smoothstep(wave_r + 12.0, 0.0, dist_click) * 0.35;
        let fade = (1.0 - age) * (1.0 - age);
        let inside = clamp(0.5 - d, 0.0, 1.0);
        a = a + (ring * 0.24 + fill * 0.14) * fade * inside * u.cursor.w;
    }

    if (a <= 0.002) {
        discard;
    }
    return vec4<f32>(u.color.rgb, clamp(a, 0.0, 0.85));
}
"#;

#[repr(C)]
#[derive(Clone, Copy)]
struct SpotlightUniforms {
    rect: [f32; 4],
    cursor: [f32; 4],
    color: [f32; 4],
    ripple: [f32; 4],
}

impl SpotlightUniforms {
    fn as_bytes(&self) -> &[u8] {
        // SAFETY: `SpotlightUniforms` is `#[repr(C)]`, plain `f32` fields with 16-byte alignment.
        unsafe {
            std::slice::from_raw_parts(
                (self as *const Self).cast::<u8>(),
                std::mem::size_of::<Self>(),
            )
        }
    }
}

/// Persistent GPU pipeline for cursor-following Spotlight border highlights.
pub struct SpotlightPipeline {
    pipeline: wgpu::RenderPipeline,
    uniform_buf: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

impl Pipeline for SpotlightPipeline {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("spotlight_border_wgsl"),
            source: wgpu::ShaderSource::Wgsl(SPOTLIGHT_WGSL.into()),
        });

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("spotlight_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("spotlight_layout"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("spotlight_pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("spotlight_uniforms"),
            size: std::mem::size_of::<SpotlightUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("spotlight_bg"),
            layout: &bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            }],
        });

        Self {
            pipeline,
            uniform_buf,
            bind_group,
        }
    }
}

#[derive(Debug, Clone)]
struct SpotlightPrimitive {
    radius: f32,
    alpha: f32,
    cursor: [f32; 2],
    ripple_pos: [f32; 2],
    ripple_age: f32,
    color: [f32; 3],
}

impl Primitive for SpotlightPrimitive {
    type Pipeline = SpotlightPipeline;

    fn prepare(
        &self,
        pipeline: &mut Self::Pipeline,
        _device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        viewport: &Viewport,
    ) {
        let scale = viewport.scale_factor();
        let max_r = bounds.width.hypot(bounds.height).max(120.0) * 0.65 * scale;
        let u = SpotlightUniforms {
            rect: [
                bounds.x * scale,
                bounds.y * scale,
                bounds.width * scale,
                bounds.height * scale,
            ],
            cursor: [
                self.cursor[0] * scale,
                self.cursor[1] * scale,
                self.radius * scale,
                self.alpha,
            ],
            color: [self.color[0], self.color[1], self.color[2], 145.0 * scale],
            ripple: [
                self.ripple_pos[0] * scale,
                self.ripple_pos[1] * scale,
                self.ripple_age,
                max_r,
            ],
        };
        queue.write_buffer(&pipeline.uniform_buf, 0, u.as_bytes());
    }

    fn draw(&self, pipeline: &Self::Pipeline, render_pass: &mut wgpu::RenderPass<'_>) -> bool {
        render_pass.set_pipeline(&pipeline.pipeline);
        render_pass.set_bind_group(0, &pipeline.bind_group, &[]);
        render_pass.draw(0..3, 0..1);
        true
    }
}

struct SpotlightProgram {
    radius: f32,
    alpha: f32,
}

impl<M> shader::Program<M> for SpotlightProgram {
    type State = ();
    type Primitive = SpotlightPrimitive;

    fn draw(
        &self,
        _state: &Self::State,
        _cursor: mouse::Cursor,
        _bounds: Rectangle,
    ) -> Self::Primitive {
        let col = seasonal_accent_color();
        let gain = if is_light() { 0.85 } else { 1.0 };
        let (ripple_pos, ripple_age) = ripple_state();
        SpotlightPrimitive {
            radius: self.radius,
            alpha: self.alpha * gain,
            cursor: cursor_pos(),
            ripple_pos,
            ripple_age,
            color: [col.r, col.g, col.b],
        }
    }
}

/// Renders a non-blocking cursor-following Spotlight border sheen over a card container.
pub fn border_glow<'a, M: 'a>(radius: f32, alpha: f32) -> Element<'a, M> {
    iced::widget::shader(SpotlightProgram { radius, alpha })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
