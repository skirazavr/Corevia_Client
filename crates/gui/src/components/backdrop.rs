//! Live GPU WGSL seasonal aurora & dithered radial backdrop for Corevia Client.
//!
//! Renders directly inside Iced's active WGPU render pass (`Primitive::draw`, zero extra passes)
//! with smooth Dark/Light cross-fading, organic drifting seasonal northern-lights lobes,
//! and 4×4 Bayer ordered dithering to eliminate 8-bit gradient banding.

use crate::theme::{frame_time_s, light_blend, raw_rgb, season_transition, seasonal_accent_color};
use corevia_core::season::Season;
use iced::mouse;
use iced::widget::shader::{self, Pipeline, Primitive, Viewport};
use iced::wgpu;
use iced::{Element, Length, Rectangle};

const BACKDROP_WGSL: &str = r#"
struct Uniforms {
    resolution: vec2<f32>,
    time_s: f32,
    light_blend: f32,
    c_left: vec4<f32>,
    c_right: vec4<f32>,
    c_accent: vec4<f32>,
    season_strength: f32,
    _pad0: f32,
    _pad1: f32,
    _pad2: f32,
};

@group(0) @binding(0) var<uniform> u: Uniforms;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> VsOut {
    var out: VsOut;
    let x = f32((idx & 1u) << 2u) - 1.0;
    let y = f32((idx & 2u) << 1u) - 1.0;
    out.pos = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>(x * 0.5 + 0.5, 0.5 - y * 0.5);
    return out;
}

fn bayer4(p: vec2<u32>) -> f32 {
    let idx = ((p.y & 3u) << 2u) | (p.x & 3u);
    var m = array<f32, 16>(
        0.0, 8.0, 2.0, 10.0,
        12.0, 4.0, 14.0, 6.0,
        3.0, 11.0, 1.0, 9.0,
        15.0, 7.0, 13.0, 5.0
    );
    return (m[idx] / 16.0 - 0.5) / 255.0;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let uv = in.uv;
    let centered = (uv - vec2<f32>(0.5, 0.42)) * vec2<f32>(1.15, 0.92);
    let dist = clamp(length(centered) / 0.95, 0.0, 1.0);

    // Dark warm obsidian & Light warm alabaster base gradients
    let dark_center = vec3<f32>(0.135, 0.092, 0.082);
    let dark_edge   = vec3<f32>(0.056, 0.052, 0.050);
    let dark_base   = mix(dark_center, dark_edge, smoothstep(0.0, 1.0, dist));

    let light_center = vec3<f32>(0.992, 0.960, 0.942);
    let light_edge   = vec3<f32>(0.928, 0.884, 0.854);
    let light_base   = mix(light_center, light_edge, smoothstep(0.0, 1.0, dist));

    var col = mix(dark_base, light_base, u.light_blend);

    // Organic drifting seasonal northern-lights / mist lobes
    let t = u.time_s * 0.28;
    let p1 = vec2<f32>(0.20 + sin(t * 0.9) * 0.09, 0.08 + cos(t * 0.7) * 0.05);
    let p2 = vec2<f32>(0.80 + cos(t * 0.8 + 1.3) * 0.09, 0.12 + sin(t * 0.65 + 0.8) * 0.06);
    let p3 = vec2<f32>(0.50 + sin(t * 0.6 + 2.4) * 0.11, 0.24 + cos(t * 0.55) * 0.05);

    let g1 = exp(-dot((uv - p1) * vec2<f32>(1.35, 2.2), (uv - p1) * vec2<f32>(1.35, 2.2)) * 3.8);
    let g2 = exp(-dot((uv - p2) * vec2<f32>(1.35, 2.2), (uv - p2) * vec2<f32>(1.35, 2.2)) * 3.8);
    let g3 = exp(-dot((uv - p3) * vec2<f32>(1.5, 2.4), (uv - p3) * vec2<f32>(1.5, 2.4)) * 4.5);

    let gain = mix(0.15, 0.11, u.light_blend) * u.season_strength;
    col = mix(col, u.c_left.rgb, clamp(g1 * gain, 0.0, 0.22));
    col = mix(col, u.c_right.rgb, clamp(g2 * gain * 0.9, 0.0, 0.20));
    col = mix(col, u.c_accent.rgb, clamp(g3 * gain * 0.55, 0.0, 0.14));

    // Subtle vertical depth veil
    let veil_a = smoothstep(0.35, 1.0, uv.y) * mix(0.34, 0.12, u.light_blend);
    let veil_rgb = mix(vec3<f32>(0.04, 0.036, 0.034), vec3<f32>(0.88, 0.84, 0.80), u.light_blend);
    col = mix(col, veil_rgb, veil_a);

    // 4x4 Bayer ordered dithering eliminates 8-bit color banding
    let d = bayer4(vec2<u32>(u32(in.pos.x), u32(in.pos.y)));
    return vec4<f32>(clamp(col + vec3<f32>(d), vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
"#;

#[repr(C)]
#[derive(Clone, Copy)]
struct BackdropUniforms {
    resolution: [f32; 2],
    time_s: f32,
    light_blend: f32,
    c_left: [f32; 4],
    c_right: [f32; 4],
    c_accent: [f32; 4],
    season_strength: f32,
    _pad0: f32,
    _pad1: f32,
    _pad2: f32,
}

impl BackdropUniforms {
    fn as_bytes(&self) -> &[u8] {
        // SAFETY: `BackdropUniforms` is `#[repr(C)]` plain `f32`s with explicit 16-byte alignment.
        unsafe {
            std::slice::from_raw_parts(
                (self as *const Self).cast::<u8>(),
                std::mem::size_of::<Self>(),
            )
        }
    }
}

/// Persistent GPU pipeline for the live WGSL seasonal backdrop.
pub struct BackdropPipeline {
    pipeline: wgpu::RenderPipeline,
    uniform_buf: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

impl Pipeline for BackdropPipeline {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("backdrop_aurora_wgsl"),
            source: wgpu::ShaderSource::Wgsl(BACKDROP_WGSL.into()),
        });

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("backdrop_bgl"),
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
            label: Some("backdrop_layout"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("backdrop_pipeline"),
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
                    blend: None,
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
            label: Some("backdrop_uniforms"),
            size: std::mem::size_of::<BackdropUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("backdrop_bg"),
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
struct BackdropPrimitive {
    time_s: f32,
    light_blend: f32,
    c_left: [f32; 4],
    c_right: [f32; 4],
    c_accent: [f32; 4],
    season_strength: f32,
}

impl Primitive for BackdropPrimitive {
    type Pipeline = BackdropPipeline;

    fn prepare(
        &self,
        pipeline: &mut Self::Pipeline,
        _device: &wgpu::Device,
        queue: &wgpu::Queue,
        _bounds: &Rectangle,
        viewport: &Viewport,
    ) {
        let u = BackdropUniforms {
            resolution: [
                viewport.physical_width().max(1) as f32,
                viewport.physical_height().max(1) as f32,
            ],
            time_s: self.time_s,
            light_blend: self.light_blend,
            c_left: self.c_left,
            c_right: self.c_right,
            c_accent: self.c_accent,
            season_strength: self.season_strength,
            _pad0: 0.0,
            _pad1: 0.0,
            _pad2: 0.0,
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

struct BackdropProgram;

impl<M> shader::Program<M> for BackdropProgram {
    type State = ();
    type Primitive = BackdropPrimitive;

    fn draw(
        &self,
        _state: &Self::State,
        _cursor: mouse::Cursor,
        _bounds: Rectangle,
    ) -> Self::Primitive {
        let (prev, curr, blend) = season_transition();
        let accent = seasonal_accent_color();
        let params_for = |s: Season| -> ([f32; 4], [f32; 4], f32) {
            if let Some((lh, rh)) = s.backdrop_tint_hexes() {
                let l = raw_rgb(lh);
                let r = raw_rgb(rh);
                ([l.r, l.g, l.b, 1.0], [r.r, r.g, r.b, 1.0], 1.0)
            } else {
                ([accent.r, accent.g, accent.b, 1.0], [0.22, 0.34, 0.48, 1.0], 0.35)
            }
        };
        let lerp4 = |a: [f32; 4], b: [f32; 4], t: f32| -> [f32; 4] {
            [
                a[0] + (b[0] - a[0]) * t,
                a[1] + (b[1] - a[1]) * t,
                a[2] + (b[2] - a[2]) * t,
                a[3] + (b[3] - a[3]) * t,
            ]
        };
        let (c_left, c_right, season_strength) = if blend >= 0.999 || prev == curr {
            params_for(curr)
        } else if blend <= 0.001 {
            params_for(prev)
        } else {
            let (l0, r0, s0) = params_for(prev);
            let (l1, r1, s1) = params_for(curr);
            (lerp4(l0, l1, blend), lerp4(r0, r1, blend), s0 + (s1 - s0) * blend)
        };
        BackdropPrimitive {
            time_s: frame_time_s(),
            light_blend: light_blend(),
            c_left,
            c_right,
            c_accent: [accent.r, accent.g, accent.b, 1.0],
            season_strength,
        }
    }
}

/// Renders the live GPU WGSL seasonal aurora & dithered radial backdrop.
pub fn view<'a, Message: 'a>() -> Element<'a, Message> {
    iced::widget::shader(BackdropProgram)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
