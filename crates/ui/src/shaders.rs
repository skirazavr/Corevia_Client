//! Reusable GPU WGSL visual effects for `corevia-ui` applications:
//! - [`ai_plasma_orb`]: Live 3D volumetric fluid plasma sphere for AI assistants.
//! - [`shockwave_overlay`]: Expanding luminous shockwave ring + radial GPU spark burst on success.
//! - [`focus_vignette`]: Soft theatrical edge vignette for Zen / Focus mode.
//! - [`shader_globe`]: Raymarched 3D rotating globe with atmosphere Fresnel & pulsing client nodes.

use iced::mouse;
use iced::widget::shader::{self, Pipeline, Primitive, Viewport};
use iced::wgpu;
use iced::{Color, Element, Length, Rectangle};

const FX_WGSL: &str = r#"
struct Uniforms {
    rect: vec4<f32>,    // (x, y, w, h) in physical pixels
    accent: vec4<f32>,  // (r, g, b, alpha)
    params: vec4<f32>,  // (time_s, intensity/busy/progress, mode, unused)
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

fn local_uv(frag_xy: vec2<f32>) -> vec2<f32> {
    return (frag_xy - u.rect.xy) / max(u.rect.zw, vec2<f32>(1.0, 1.0));
}

// Mode 0: 3D Volumetric AI Plasma Orb
@fragment
fn fs_orb(in: VsOut) -> @location(0) vec4<f32> {
    let uv = local_uv(in.pos.xy) * 2.0 - vec2<f32>(1.0, 1.0);
    let r = length(uv);
    if (r > 1.0) {
        discard;
    }
    let t = u.params.x * mix(1.15, 3.2, u.params.y);
    let z = sqrt(max(0.0, 1.0 - r * r));
    let n = vec3<f32>(uv.x, uv.y, z);

    // Swirling fluid plasma ribbons inside the sphere
    let swirl1 = sin(n.x * 4.5 + t) * cos(n.y * 4.2 - t * 0.8) + sin(n.z * 5.0 + t * 1.3);
    let swirl2 = cos(n.x * 6.0 - n.y * 4.8 + t * 1.5);
    let plasma = clamp(0.5 + 0.35 * swirl1 + 0.2 * swirl2, 0.0, 1.0);

    // Fresnel rim lighting + soft inner core strictly in the active theme's accent palette
    let fresnel = pow(1.0 - z, 2.2);
    let core = smoothstep(0.95, 0.05, r);
    let deep = u.accent.rgb * 0.28;
    let bright = mix(u.accent.rgb, vec3<f32>(1.0, 0.96, 0.96), 0.42);
    var col = mix(deep, bright, plasma);
    col += u.accent.rgb * (fresnel * 1.10 + core * 0.32);
    col += vec3<f32>(1.0, 0.98, 0.97) * pow(max(0.0, dot(n, normalize(vec3<f32>(-0.4, -0.5, 0.8)))), 8.0) * 0.45;

    let edge_aa = smoothstep(1.0, 0.88, r);
    return vec4<f32>(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)), edge_aa * u.accent.a);
}

// Mode 1: Expanding Success Shockwave + Radial GPU Sparks
@fragment
fn fs_shockwave(in: VsOut) -> @location(0) vec4<f32> {
    let uv = local_uv(in.pos.xy);
    let aspect = u.rect.z / max(u.rect.w, 1.0);
    let p = (uv - vec2<f32>(0.5, 0.5)) * vec2<f32>(aspect, 1.0);
    let d = length(p);
    let prog = clamp(u.params.y, 0.0, 1.0);
    let fade = (1.0 - prog) * (1.0 - prog);

    let radius = prog * 0.88;
    let ring = exp(-pow((d - radius) / 0.032, 2.0)) * 0.68;
    let inner_ring = exp(-pow((d - radius * 0.72) / 0.022, 2.0)) * 0.32;

    // Radial micro-sparks along the expanding front
    let angle = atan2(p.y, p.x);
    let rays = pow(max(0.0, cos(angle * 18.0 + prog * 4.0)), 10.0);
    let sparks = rays * exp(-pow((d - radius * 0.94) / 0.045, 2.0)) * 0.85;

    let intensity = (ring + inner_ring + sparks) * fade * u.accent.a;
    if (intensity < 0.002) {
        discard;
    }
    let col = u.accent.rgb * 1.15 + vec3<f32>(0.25, 0.22, 0.18) * sparks;
    return vec4<f32>(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)), clamp(intensity, 0.0, 0.85));
}

// Mode 2: Soft Theatrical Focus Vignette
@fragment
fn fs_vignette(in: VsOut) -> @location(0) vec4<f32> {
    if (u.params.y <= 0.001) {
        discard;
    }
    let uv = local_uv(in.pos.xy);
    let p = (uv - vec2<f32>(0.5, 0.5)) * vec2<f32>(1.12, 1.12);
    let d = length(p);
    let vig = smoothstep(0.45, 0.98, d) * u.params.y * u.accent.a;
    return vec4<f32>(u.accent.rgb, clamp(vig, 0.0, 0.42));
}

// Mode 3: Raymarched 3D Rotating Shader Globe
@fragment
fn fs_globe(in: VsOut) -> @location(0) vec4<f32> {
    let uv = local_uv(in.pos.xy) * 2.0 - vec2<f32>(1.0, 1.0);
    let r = length(uv);
    if (r > 1.0) {
        discard;
    }
    let z = sqrt(max(0.0, 1.0 - r * r));
    let n = vec3<f32>(uv.x, uv.y, z);
    let t = u.params.x * 0.45;

    let lon = atan2(n.x, n.z) + t;
    let lat = asin(clamp(n.y, -1.0, 1.0));

    // Glowing latitude / longitude wireframe
    let grid_lon = smoothstep(0.93, 0.99, abs(cos(lon * 6.0)));
    let grid_lat = smoothstep(0.93, 0.99, abs(cos(lat * 6.0)));
    let grid = max(grid_lon, grid_lat) * 0.42;

    // Pulsing client/currency city beacons on the globe surface
    let b1 = exp(-pow(fract((lon + 0.8) / 6.283) - 0.5, 2.0) * 180.0 - pow(lat - 0.42, 2.0) * 65.0);
    let b2 = exp(-pow(fract((lon - 1.3) / 6.283) - 0.5, 2.0) * 180.0 - pow(lat + 0.25, 2.0) * 65.0);
    let b3 = exp(-pow(fract((lon + 2.5) / 6.283) - 0.5, 2.0) * 180.0 - pow(lat - 0.15, 2.0) * 65.0);
    let pulse = 0.65 + 0.35 * sin(u.params.x * 3.0);
    let beacons = clamp((b1 + b2 + b3) * pulse, 0.0, 1.0);

    let fresnel = pow(1.0 - z, 2.4);
    let base = vec3<f32>(0.07, 0.09, 0.12) * (0.65 + 0.35 * z);
    var col = base + u.accent.rgb * (grid + fresnel * 0.85) + vec3<f32>(0.98, 0.85, 0.45) * beacons * 1.1;

    let aa = smoothstep(1.0, 0.92, r);
    return vec4<f32>(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)), aa * u.accent.a);
}
"#;

#[repr(C)]
#[derive(Clone, Copy)]
struct FxUniforms {
    rect: [f32; 4],
    accent: [f32; 4],
    params: [f32; 4],
}

impl FxUniforms {
    fn as_bytes(&self) -> &[u8] {
        // SAFETY: `FxUniforms` is `#[repr(C)]` plain `f32` arrays with 16-byte alignment.
        unsafe {
            std::slice::from_raw_parts(
                (self as *const Self).cast::<u8>(),
                std::mem::size_of::<Self>(),
            )
        }
    }
}

fn build_fx_pipeline(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    entry_point: &'static str,
    label: &'static str,
) -> (wgpu::RenderPipeline, wgpu::Buffer, wgpu::BindGroup) {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(FX_WGSL.into()),
    });
    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("fx_bgl"),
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
        label: Some("fx_layout"),
        bind_group_layouts: &[&bgl],
        push_constant_ranges: &[],
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            buffers: &[],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some(entry_point),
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
        label: Some("fx_uniforms"),
        size: std::mem::size_of::<FxUniforms>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("fx_bg"),
        layout: &bgl,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: uniform_buf.as_entire_binding(),
        }],
    });
    (pipeline, uniform_buf, bind_group)
}

macro_rules! define_fx_shader {
    ($pipeline:ident, $prim:ident, $prog:ident, $entry:literal, $label:literal) => {
        pub struct $pipeline {
            pipeline: wgpu::RenderPipeline,
            uniform_buf: wgpu::Buffer,
            bind_group: wgpu::BindGroup,
        }

        impl Pipeline for $pipeline {
            fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
                let (pipeline, uniform_buf, bind_group) =
                    build_fx_pipeline(device, format, $entry, $label);
                Self {
                    pipeline,
                    uniform_buf,
                    bind_group,
                }
            }
        }

        #[derive(Debug, Clone)]
        struct $prim {
            time_s: f32,
            param: f32,
            accent: [f32; 4],
        }

        impl Primitive for $prim {
            type Pipeline = $pipeline;

            fn prepare(
                &self,
                pipeline: &mut Self::Pipeline,
                _device: &wgpu::Device,
                queue: &wgpu::Queue,
                bounds: &Rectangle,
                viewport: &Viewport,
            ) {
                let scale = viewport.scale_factor();
                let u = FxUniforms {
                    rect: [
                        bounds.x * scale,
                        bounds.y * scale,
                        (bounds.width * scale).max(1.0),
                        (bounds.height * scale).max(1.0),
                    ],
                    accent: self.accent,
                    params: [self.time_s, self.param, 0.0, 0.0],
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

        struct $prog {
            time_s: f32,
            param: f32,
            accent: [f32; 4],
        }

        impl<M> shader::Program<M> for $prog {
            type State = ();
            type Primitive = $prim;

            fn draw(
                &self,
                _state: &Self::State,
                _cursor: mouse::Cursor,
                _bounds: Rectangle,
            ) -> Self::Primitive {
                $prim {
                    time_s: self.time_s,
                    param: self.param,
                    accent: self.accent,
                }
            }
        }
    };
}

define_fx_shader!(OrbPipeline, OrbPrimitive, OrbProgram, "fs_orb", "fx_ai_plasma_orb");
define_fx_shader!(
    ShockwavePipeline,
    ShockwavePrimitive,
    ShockwaveProgram,
    "fs_shockwave",
    "fx_shockwave"
);
define_fx_shader!(
    VignettePipeline,
    VignettePrimitive,
    VignetteProgram,
    "fs_vignette",
    "fx_focus_vignette"
);
define_fx_shader!(
    GlobePipeline,
    GlobePrimitive,
    GlobeProgram,
    "fs_globe",
    "fx_shader_globe"
);

/// Renders a live 3D volumetric WGSL AI Plasma Orb (`size x size` logical px).
pub fn ai_plasma_orb<'a, M: 'a>(
    time_s: f32,
    accent: Color,
    busy: bool,
    alpha: f32,
    size: f32,
) -> Element<'a, M> {
    iced::widget::shader(OrbProgram {
        time_s,
        param: if busy { 1.0 } else { 0.0 },
        accent: [accent.r, accent.g, accent.b, alpha.clamp(0.0, 1.0)],
    })
    .width(Length::Fixed(size))
    .height(Length::Fixed(size))
    .into()
}

/// Renders a full-screen GPU shockwave ring + radial spark burst (`progress` in `0.0..=1.0`).
pub fn shockwave_overlay<'a, M: 'a>(
    progress: f32,
    accent: Color,
    alpha: f32,
) -> Element<'a, M> {
    iced::widget::shader(ShockwaveProgram {
        time_s: progress,
        param: progress.clamp(0.0, 1.0),
        accent: [accent.r, accent.g, accent.b, alpha.clamp(0.0, 1.0)],
    })
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// Renders a soft theatrical edge vignette for Zen / Focus mode (`strength` in `0.0..=1.0`).
pub fn focus_vignette<'a, M: 'a>(strength: f32) -> Element<'a, M> {
    iced::widget::shader(VignetteProgram {
        time_s: 0.0,
        param: strength.clamp(0.0, 1.0),
        accent: [0.02, 0.024, 0.03, 1.0],
    })
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// Renders an interactive raymarched 3D rotating Earth globe with glowing client beacons.
pub fn shader_globe<'a, M: 'a>(
    time_s: f32,
    accent: Color,
    alpha: f32,
    size: f32,
) -> Element<'a, M> {
    iced::widget::shader(GlobeProgram {
        time_s,
        param: 0.0,
        accent: [accent.r, accent.g, accent.b, alpha.clamp(0.0, 1.0)],
    })
    .width(Length::Fixed(size))
    .height(Length::Fixed(size))
    .into()
}
