//! Single-pass GPU WGSL Variable-Radius Progressive Blur shader for scroll viewport edges.
//!
//! Replaces hard razor-edge clipping at the top and bottom of scrollable pages with a
//! native macOS Sequoia / iOS 18 progressive blur + gentle mist dissolve.
//! Reuses the `COPY_SRC` swapchain patch in `patches/iced_wgpu` and skips all GPU work
//! whenever `top_k <= 0.01 && bottom_k <= 0.01`.

use crate::components::controls::{get_page_scroll_overflow, get_page_scroll_y};
use crate::theme::{light_blend, mix, raw_rgb, rgb};
use iced::mouse;
use iced::widget::shader::{self, Pipeline, Primitive, Viewport};
use iced::wgpu;
use iced::{Element, Length, Rectangle};

const SCROLL_BLUR_WGSL: &str = r#"
struct Uniforms {
    rect: vec4<f32>,       // (x, y, w, h) in physical pixels
    params: vec4<f32>,     // (top_k, bottom_k, top_h_px, bot_h_px)
    tex_scale: vec4<f32>,  // (1/tex_w, 1/tex_h, scale_factor, 0.0)
    mist_rgb: vec4<f32>,   // (r, g, b, mist_strength)
};

@group(0) @binding(0) var src_tex: texture_2d<f32>;
@group(0) @binding(1) var src_sampler: sampler;
@group(0) @binding(2) var<uniform> u: Uniforms;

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

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let px = in.pos.xy;
    let rx0 = u.rect.x;
    let ry0 = u.rect.y;
    let rx1 = rx0 + u.rect.z;
    let ry1 = ry0 + u.rect.w;

    if (px.x < rx0 || px.x > rx1 || px.y < ry0 || px.y > ry1) {
        discard;
    }

    var k = 0.0;
    if (u.params.x > 0.005 && px.y < ry0 + u.params.z) {
        let kt = clamp(1.0 - (px.y - ry0) / max(u.params.z, 1.0), 0.0, 1.0) * u.params.x;
        k = max(k, kt);
    }
    if (u.params.y > 0.005 && px.y > ry1 - u.params.w) {
        let kb = clamp(1.0 - (ry1 - px.y) / max(u.params.w, 1.0), 0.0, 1.0) * u.params.y;
        k = max(k, kb);
    }

    if (k <= 0.004) {
        discard;
    }

    let p = k * k;
    let radius = p * 9.0 * max(u.tex_scale.z, 1.0);
    let inv_tex = u.tex_scale.xy;

    // Clamp UV strictly inside the scroll viewport so colors never bleed from title bar or sidebar
    let uv_min = vec2<f32>(rx0 + 1.0, ry0 + 1.0) * inv_tex;
    let uv_max = vec2<f32>(rx1 - 1.0, ry1 - 1.0) * inv_tex;
    let base_uv = clamp(in.uv, uv_min, uv_max);

    // 13-tap 2-ring Gaussian progressive blur
    var sum = textureSampleLevel(src_tex, src_sampler, base_uv, 0.0).rgb * 0.16;

    // Inner ring (6 taps at 0.45 * radius)
    let r1 = radius * 0.45;
    let w1 = 0.08;
    sum += textureSampleLevel(src_tex, src_sampler, clamp(base_uv + vec2<f32>( r1,  0.0) * inv_tex, uv_min, uv_max), 0.0).rgb * w1;
    sum += textureSampleLevel(src_tex, src_sampler, clamp(base_uv + vec2<f32>(-r1,  0.0) * inv_tex, uv_min, uv_max), 0.0).rgb * w1;
    sum += textureSampleLevel(src_tex, src_sampler, clamp(base_uv + vec2<f32>( r1 * 0.5,  r1 * 0.866) * inv_tex, uv_min, uv_max), 0.0).rgb * w1;
    sum += textureSampleLevel(src_tex, src_sampler, clamp(base_uv + vec2<f32>(-r1 * 0.5,  r1 * 0.866) * inv_tex, uv_min, uv_max), 0.0).rgb * w1;
    sum += textureSampleLevel(src_tex, src_sampler, clamp(base_uv + vec2<f32>( r1 * 0.5, -r1 * 0.866) * inv_tex, uv_min, uv_max), 0.0).rgb * w1;
    sum += textureSampleLevel(src_tex, src_sampler, clamp(base_uv + vec2<f32>(-r1 * 0.5, -r1 * 0.866) * inv_tex, uv_min, uv_max), 0.0).rgb * w1;

    // Outer ring (6 taps at 1.0 * radius, rotated 30 deg)
    let r2 = radius;
    let w2 = 0.06;
    sum += textureSampleLevel(src_tex, src_sampler, clamp(base_uv + vec2<f32>( 0.0,  r2) * inv_tex, uv_min, uv_max), 0.0).rgb * w2;
    sum += textureSampleLevel(src_tex, src_sampler, clamp(base_uv + vec2<f32>( 0.0, -r2) * inv_tex, uv_min, uv_max), 0.0).rgb * w2;
    sum += textureSampleLevel(src_tex, src_sampler, clamp(base_uv + vec2<f32>( r2 * 0.866,  r2 * 0.5) * inv_tex, uv_min, uv_max), 0.0).rgb * w2;
    sum += textureSampleLevel(src_tex, src_sampler, clamp(base_uv + vec2<f32>(-r2 * 0.866,  r2 * 0.5) * inv_tex, uv_min, uv_max), 0.0).rgb * w2;
    sum += textureSampleLevel(src_tex, src_sampler, clamp(base_uv + vec2<f32>( r2 * 0.866, -r2 * 0.5) * inv_tex, uv_min, uv_max), 0.0).rgb * w2;
    sum += textureSampleLevel(src_tex, src_sampler, clamp(base_uv + vec2<f32>(-r2 * 0.866, -r2 * 0.5) * inv_tex, uv_min, uv_max), 0.0).rgb * w2;

    let mist = p * u.mist_rgb.a;
    let final_rgb = mix(sum, u.mist_rgb.rgb, mist);
    let edge_a = clamp(k * 1.35, 0.0, 1.0);
    return vec4<f32>(final_rgb, edge_a);
}
"#;

#[repr(C)]
#[derive(Clone, Copy)]
struct ScrollBlurUniforms {
    rect: [f32; 4],
    params: [f32; 4],
    tex_scale: [f32; 4],
    mist_rgb: [f32; 4],
}

impl ScrollBlurUniforms {
    fn as_bytes(&self) -> &[u8] {
        // SAFETY: `ScrollBlurUniforms` is `#[repr(C)]` with plain `f32` fields and 16-byte alignment.
        unsafe {
            std::slice::from_raw_parts(
                (self as *const Self).cast::<u8>(),
                std::mem::size_of::<Self>(),
            )
        }
    }
}

struct ScrollBlurTarget {
    width: u32,
    height: u32,
    src_tex: wgpu::Texture,
    bg: wgpu::BindGroup,
}

/// Persistent GPU pipeline for the single-pass progressive scroll-edge blur.
pub struct ScrollBlurPipeline {
    format: wgpu::TextureFormat,
    bgl: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    pipeline: wgpu::RenderPipeline,
    uniform_buf: wgpu::Buffer,
    target: Option<ScrollBlurTarget>,
}

impl ScrollBlurPipeline {
    fn ensure_target(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        if self
            .target
            .as_ref()
            .is_some_and(|t| t.width == width && t.height == height)
        {
            return;
        }
        let src_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("scroll_blur_src"),
            size: wgpu::Extent3d {
                width: width.max(1),
                height: height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = src_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("scroll_blur_bg"),
            layout: &self.bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: self.uniform_buf.as_entire_binding(),
                },
            ],
        });
        self.target = Some(ScrollBlurTarget {
            width,
            height,
            src_tex,
            bg,
        });
    }
}

impl Pipeline for ScrollBlurPipeline {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("scroll_blur_wgsl"),
            source: wgpu::ShaderSource::Wgsl(SCROLL_BLUR_WGSL.into()),
        });

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("scroll_blur_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("scroll_blur_layout"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("scroll_blur_pipeline"),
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

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("scroll_blur_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("scroll_blur_uniforms"),
            size: std::mem::size_of::<ScrollBlurUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            format,
            bgl,
            sampler,
            pipeline,
            uniform_buf,
            target: None,
        }
    }
}

/// GPU shader primitive rendering progressive blur on the top and bottom edges of a scroll viewport.
#[derive(Debug, Clone)]
pub struct ScrollBlurPrimitive {
    pub top_k: f32,
    pub bottom_k: f32,
    pub mist_rgb: [f32; 4],
}

impl ScrollBlurPrimitive {
    /// Constructs a progressive blur primitive tinted to match the active Dark/Light & seasonal theme.
    pub fn new(top_k: f32, bottom_k: f32) -> Self {
        let blend = light_blend();
        let dark_mist = rgb(0x161416);
        let light_mist = raw_rgb(0xf4f1ee);
        let mist = mix(dark_mist, light_mist, blend);
        let mist_strength = 0.44 - 0.08 * blend;
        Self {
            top_k: top_k.clamp(0.0, 1.0),
            bottom_k: bottom_k.clamp(0.0, 1.0),
            mist_rgb: [mist.r, mist.g, mist.b, mist_strength],
        }
    }
}

impl Primitive for ScrollBlurPrimitive {
    type Pipeline = ScrollBlurPipeline;

    fn prepare(
        &self,
        pipeline: &mut Self::Pipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        viewport: &Viewport,
    ) {
        if self.top_k <= 0.01 && self.bottom_k <= 0.01 {
            return;
        }
        let pw = viewport.physical_width().max(1);
        let ph = viewport.physical_height().max(1);
        pipeline.ensure_target(device, pw, ph);

        let s = viewport.scale_factor();
        let u = ScrollBlurUniforms {
            rect: [bounds.x * s, bounds.y * s, bounds.width * s, bounds.height * s],
            params: [self.top_k, self.bottom_k, 38.0 * s, 44.0 * s],
            tex_scale: [1.0 / pw as f32, 1.0 / ph as f32, s, 0.0],
            mist_rgb: self.mist_rgb,
        };
        queue.write_buffer(&pipeline.uniform_buf, 0, u.as_bytes());
    }

    fn render(
        &self,
        pipeline: &Self::Pipeline,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        _clip_bounds: &Rectangle<u32>,
    ) {
        if self.top_k <= 0.01 && self.bottom_k <= 0.01 {
            return;
        }
        let Some(t) = pipeline.target.as_ref() else {
            return;
        };
        let src_tex = target.texture();
        if src_tex.width() != t.width || src_tex.height() != t.height {
            return;
        }

        encoder.copy_texture_to_texture(
            src_tex.as_image_copy(),
            t.src_tex.as_image_copy(),
            wgpu::Extent3d {
                width: t.width,
                height: t.height,
                depth_or_array_layers: 1,
            },
        );

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("scroll_blur_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_pipeline(&pipeline.pipeline);
        pass.set_bind_group(0, &t.bg, &[]);
        pass.draw(0..3, 0..1);
    }
}

fn smoothstep01(x: f32) -> f32 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

struct ScrollBlurProgram {
    page_idx: usize,
    alpha: f32,
}

impl<M> shader::Program<M> for ScrollBlurProgram {
    type State = ();
    type Primitive = ScrollBlurPrimitive;

    fn draw(
        &self,
        _state: &Self::State,
        _cursor: mouse::Cursor,
        _bounds: Rectangle,
    ) -> Self::Primitive {
        if self.alpha <= 0.001 {
            return ScrollBlurPrimitive::new(0.0, 0.0);
        }
        let overflow = get_page_scroll_overflow(self.page_idx);
        if overflow <= 4.0 {
            return ScrollBlurPrimitive::new(0.0, 0.0);
        }
        let scroll_y = get_page_scroll_y(self.page_idx).clamp(0.0, overflow);
        let top_k = self.alpha * smoothstep01(scroll_y / 20.0);
        let bottom_k = self.alpha * smoothstep01((overflow - scroll_y) / 20.0);
        ScrollBlurPrimitive::new(top_k, bottom_k)
    }
}

/// Renders the non-blocking GPU progressive blur overlay for a scrollable page viewport.
pub fn view<'a, M: 'a>(page_idx: usize, alpha: f32) -> Element<'a, M> {
    iced::widget::shader(ScrollBlurProgram { page_idx, alpha })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
