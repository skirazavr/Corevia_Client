//! Single-pass GPU WGSL physical Bloom shader for the festive Christmas & New Year garland.
//!
//! Renders the anti-aliased scalloped catenary wire, hanging teardrop LED bulbs,
//! and continuous physical inverse-square HDR glow (`1 / (1 + d^2 / r^2)`) in one
//! zero-allocation GPU fragment pass directly inside Iced's render pass.

use crate::theme::is_light;
use corevia_core::season::Season;
use iced::mouse;
use iced::widget::shader::{self, Pipeline, Primitive, Viewport};
use iced::wgpu;
use iced::{Element, Length, Rectangle};

const GARLAND_WGSL: &str = r#"
struct Uniforms {
    origin_size: vec4<f32>, // (origin_x, origin_y, width, height) in physical pixels
    params: vec4<f32>,      // (time_s, scale, is_newyear, is_light)
    extra: vec4<f32>,       // (opacity, 0, 0, 0)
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

fn wire_y(lx: f32) -> f32 {
    let span = 124.0;
    let t = fract(lx / span);
    let inv = 1.0 - t;
    return inv * inv * 1.5 + 2.0 * inv * t * 15.0 + t * t * 1.5;
}

fn bulb_color(idx: i32, is_newyear: f32) -> vec3<f32> {
    let m = ((idx % 4) + 4) % 4;
    if (is_newyear > 0.5) {
        if (m == 0) { return vec3<f32>(0.984, 0.749, 0.141); } // Gold
        if (m == 1) { return vec3<f32>(0.220, 0.741, 0.973); } // Cyan
        if (m == 2) { return vec3<f32>(0.753, 0.518, 0.988); } // Violet
        return vec3<f32>(0.878, 0.949, 0.996);                 // Ice White
    }
    if (m == 0) { return vec3<f32>(0.937, 0.267, 0.267); }     // Festive Red
    if (m == 1) { return vec3<f32>(0.984, 0.749, 0.141); }     // Warm Gold
    if (m == 2) { return vec3<f32>(0.133, 0.773, 0.369); }     // Pine Emerald
    return vec3<f32>(0.996, 0.953, 0.780);                     // Warm Snow
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let s = max(u.params.y, 0.5);
    let lp = (in.pos.xy - u.origin_size.xy) / s;
    let w_logical = u.origin_size.z / s;
    if (lp.y < -2.0 || lp.y > 42.0) {
        discard;
    }

    var accum_rgb = vec3<f32>(0.0);
    var accum_a = 0.0;

    // 1. Anti-aliased catenary wire
    let wy = wire_y(lp.x);
    let dw = abs(lp.y - wy);
    let wire_a = clamp(1.1 - dw, 0.0, 1.0) * select(0.38, 0.44, u.params.w > 0.5);
    let wire_rgb = select(vec3<f32>(0.58, 0.64, 0.72), vec3<f32>(0.20, 0.25, 0.33), u.params.w > 0.5);
    accum_rgb = wire_rgb * wire_a;
    accum_a = wire_a;

    // 2. Evaluate nearest 3 bulbs for continuous physical inverse-square HDR bloom
    let spacing = 50.0;
    let base_idx = i32(floor(lp.x / spacing));
    let t = u.params.x;

    for (var di: i32 = -1; di <= 1; di = di + 1) {
        let idx = base_idx + di;
        let bx = (f32(idx) + 0.5) * spacing;
        if (bx < 12.0 || bx > w_logical - 12.0) {
            continue;
        }
        let by = wire_y(bx);
        let speed = 1.8 + f32(((idx % 4) + 4) % 4) * 0.35;
        let twinkle = 0.64 + 0.36 * sin(t * speed + f32(idx) * 0.73);
        let col = bulb_color(idx, u.params.z);

        // Socket
        let dp_cap = lp - vec2<f32>(bx, by + 1.3);
        if (abs(dp_cap.x) < 1.9 && abs(dp_cap.y) < 1.7) {
            accum_rgb = vec3<f32>(0.28, 0.33, 0.41);
            accum_a = max(accum_a, 0.92);
        }

        // Physical inverse-square bloom halo (band-free continuous falloff!)
        let bcenter = vec2<f32>(bx, by + 7.4);
        let dvec = lp - bcenter;
        let d2 = dot(dvec, dvec);
        let bloom = (1.0 / (1.0 + d2 / 26.0)) * 0.52 * twinkle * smoothstep(24.0, 0.0, sqrt(d2));
        accum_rgb += col * bloom;
        accum_a = max(accum_a, clamp(bloom * 1.15, 0.0, 0.92));

        // Teardrop LED bulb core
        let ell = dvec / vec2<f32>(3.3, 4.9);
        let ed = length(ell);
        let core_a = clamp((1.0 - ed) * 4.0, 0.0, 1.0) * 0.96 * twinkle;
        if (core_a > 0.01) {
            let glint = exp(-dot(lp - vec2<f32>(bx - 1.0, by + 5.8), lp - vec2<f32>(bx - 1.0, by + 5.8)) * 0.9);
            let bulb_rgb = mix(col, vec3<f32>(1.0), clamp(glint * 0.72, 0.0, 0.85));
            accum_rgb = mix(accum_rgb, bulb_rgb, core_a);
            accum_a = max(accum_a, core_a);
        }
    }

    let out_a = clamp(accum_a * u.extra.x, 0.0, 1.0);
    if (out_a <= 0.004) {
        discard;
    }
    return vec4<f32>(min(accum_rgb, vec3<f32>(1.0)), out_a);
}
"#;

#[repr(C)]
#[derive(Clone, Copy)]
struct GarlandUniforms {
    origin_size: [f32; 4],
    params: [f32; 4],
    extra: [f32; 4],
}

impl GarlandUniforms {
    fn as_bytes(&self) -> &[u8] {
        // SAFETY: `GarlandUniforms` is `#[repr(C)]`, plain `f32` fields with 16-byte alignment.
        unsafe {
            std::slice::from_raw_parts(
                (self as *const Self).cast::<u8>(),
                std::mem::size_of::<Self>(),
            )
        }
    }
}

/// Persistent GPU pipeline for the single-pass physical bloom garland.
pub struct GarlandPipeline {
    pipeline: wgpu::RenderPipeline,
    uniform_buf: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

impl Pipeline for GarlandPipeline {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("garland_bloom_wgsl"),
            source: wgpu::ShaderSource::Wgsl(GARLAND_WGSL.into()),
        });

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("garland_bgl"),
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
            label: Some("garland_layout"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("garland_pipeline"),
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
            label: Some("garland_uniforms"),
            size: std::mem::size_of::<GarlandUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("garland_bg"),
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
struct GarlandPrimitive {
    time_s: f32,
    is_newyear: bool,
    light: bool,
    opacity: f32,
}

impl Primitive for GarlandPrimitive {
    type Pipeline = GarlandPipeline;

    fn prepare(
        &self,
        pipeline: &mut Self::Pipeline,
        _device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        viewport: &Viewport,
    ) {
        let scale = viewport.scale_factor();
        let u = GarlandUniforms {
            origin_size: [
                bounds.x * scale,
                bounds.y * scale,
                bounds.width * scale,
                bounds.height * scale,
            ],
            params: [
                self.time_s,
                scale,
                if self.is_newyear { 1.0 } else { 0.0 },
                if self.light { 1.0 } else { 0.0 },
            ],
            extra: [self.opacity.clamp(0.0, 1.0), 0.0, 0.0, 0.0],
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

struct GarlandProgram {
    time_s: f32,
    is_newyear: bool,
    light: bool,
    opacity: f32,
}

impl<M> shader::Program<M> for GarlandProgram {
    type State = ();
    type Primitive = GarlandPrimitive;

    fn draw(
        &self,
        _state: &Self::State,
        _cursor: mouse::Cursor,
        _bounds: Rectangle,
    ) -> Self::Primitive {
        GarlandPrimitive {
            time_s: self.time_s,
            is_newyear: self.is_newyear,
            light: self.light,
            opacity: self.opacity,
        }
    }
}

/// Renders the `44 px` top festive string-light garland strip with GPU inverse-square HDR bloom.
pub fn view<'a, M: 'a>(season: Season, time_s: f32, opacity: f32) -> Element<'a, M> {
    iced::widget::shader(GarlandProgram {
        time_s,
        is_newyear: season == Season::NewYear,
        light: is_light(),
        opacity: opacity.clamp(0.0, 1.0),
    })
    .width(Length::Fill)
    .height(44.0)
    .into()
}
