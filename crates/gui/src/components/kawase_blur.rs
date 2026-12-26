//! Native GPU Dual Kawase Blur backdrop & rounded-SDF frosted glass widget for Corevia Client.
//!
//! Powered by a 1-line `COPY_SRC` swapchain patch in `patches/iced_wgpu` and a
//! 4-pass WGSL Dual Kawase pyramid:
//! 1. Zero-CPU VRAM copy from the active swapchain framebuffer (`target.texture()`) to `full_src`.
//! 2. 5-tap Kawase Downsample (`full -> half`, `half -> quarter`).
//! 3. 8-tap Kawase Upsample (`quarter -> half`, `half -> target`) with optional rounded-rectangle
//!    SDF anti-aliased clipping (`frosted_panel`) for popovers, menus, and glass panels.

use crate::theme::is_light;
use iced::advanced::layout;
use iced::advanced::renderer;
use iced::advanced::widget::{self, Tree, Widget};
use iced::advanced::{Clipboard, Layout, Shell};
use iced::mouse;
use iced::widget::shader::{self, Pipeline, Primitive, Viewport};
use iced::wgpu;
use iced::{Element, Event, Length, Rectangle, Size};
use std::num::NonZeroU64;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Maximum concurrent Kawase blur surfaces rendered in a single frame.
const MAX_SLOTS: usize = 32;

/// WGSL Dual Kawase Blur shader (fullscreen triangle + 5-tap downsample + 8-tap upsample/SDF composite).
const KAWASE_WGSL: &str = r#"
struct Uniforms {
    texel_size: vec2<f32>,
    offset: f32,
    scrim_alpha: f32,
    scrim_rgb: vec4<f32>,
    rect: vec4<f32>,       // (x, y, w, h) in physical pixels
    sdf_params: vec4<f32>, // (radius_px, rounded_flag, opacity, blend_flag)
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

fn sd_rounded_box(p: vec2<f32>, half_size: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - half_size + vec2<f32>(r, r);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0, 0.0))) - r;
}

@fragment
fn fs_downsample(in: VsOut) -> @location(0) vec4<f32> {
    let hp = u.texel_size * u.offset;
    var sum = textureSample(src_tex, src_sampler, in.uv) * 4.0;
    sum += textureSample(src_tex, src_sampler, in.uv - hp);
    sum += textureSample(src_tex, src_sampler, in.uv + hp);
    sum += textureSample(src_tex, src_sampler, in.uv + vec2<f32>(hp.x, -hp.y));
    sum += textureSample(src_tex, src_sampler, in.uv - vec2<f32>(hp.x, -hp.y));
    return sum / 8.0;
}

@fragment
fn fs_upsample(in: VsOut) -> @location(0) vec4<f32> {
    let hp = u.texel_size * u.offset;
    var sum = textureSample(src_tex, src_sampler, in.uv + vec2<f32>(-hp.x * 2.0, 0.0));
    sum += textureSample(src_tex, src_sampler, in.uv + vec2<f32>(-hp.x, hp.y)) * 2.0;
    sum += textureSample(src_tex, src_sampler, in.uv + vec2<f32>(0.0, hp.y * 2.0));
    sum += textureSample(src_tex, src_sampler, in.uv + vec2<f32>(hp.x, hp.y)) * 2.0;
    sum += textureSample(src_tex, src_sampler, in.uv + vec2<f32>(hp.x * 2.0, 0.0));
    sum += textureSample(src_tex, src_sampler, in.uv + vec2<f32>(hp.x, -hp.y)) * 2.0;
    sum += textureSample(src_tex, src_sampler, in.uv + vec2<f32>(0.0, -hp.y * 2.0));
    sum += textureSample(src_tex, src_sampler, in.uv + vec2<f32>(-hp.x, -hp.y)) * 2.0;
    let blurred = sum / 12.0;
    let rgb = mix(blurred.rgb, u.scrim_rgb.rgb, u.scrim_alpha);

    if (u.sdf_params.y > 0.5) {
        let half_size = u.rect.zw * 0.5;
        let center = u.rect.xy + half_size;
        let d = sd_rounded_box(in.pos.xy - center, half_size, u.sdf_params.x);
        if (d > 1.0) {
            discard;
        }
        let edge_a = clamp(0.5 - d, 0.0, 1.0) * u.sdf_params.z;
        return vec4<f32>(rgb, edge_a);
    }

    let out_a = select(1.0, u.sdf_params.z, u.sdf_params.w > 0.5);
    return vec4<f32>(rgb, out_a);
}
"#;

#[repr(C)]
#[derive(Clone, Copy)]
struct KawaseUniforms {
    texel_size: [f32; 2],
    offset: f32,
    scrim_alpha: f32,
    scrim_rgb: [f32; 4],
    rect: [f32; 4],
    sdf_params: [f32; 4],
}

impl KawaseUniforms {
    fn as_bytes(&self) -> &[u8] {
        // SAFETY: `KawaseUniforms` is `#[repr(C)]`, plain `f32` fields with no padding.
        unsafe {
            std::slice::from_raw_parts(
                (self as *const Self).cast::<u8>(),
                std::mem::size_of::<Self>(),
            )
        }
    }
}

struct BlurTargets {
    width: u32,
    height: u32,
    full_src: wgpu::Texture,
    half_tex: wgpu::Texture,
    quarter_tex: wgpu::Texture,
    full_view: wgpu::TextureView,
    half_view: wgpu::TextureView,
    quarter_view: wgpu::TextureView,
    bg_down1: wgpu::BindGroup,
    bg_down2: wgpu::BindGroup,
    bg_up1: wgpu::BindGroup,
    bg_up2: wgpu::BindGroup,
}

/// Persistent GPU pipeline and ping-pong mip pyramid for Dual Kawase Blur.
pub struct KawasePipeline {
    format: wgpu::TextureFormat,
    bgl: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    down_pipeline: wgpu::RenderPipeline,
    up_pipeline: wgpu::RenderPipeline,
    up_blend_pipeline: wgpu::RenderPipeline,
    uniform_buf: wgpu::Buffer,
    uniform_stride: usize,
    next_slot: usize,
    targets: Option<BlurTargets>,
}

impl KawasePipeline {
    fn create_tex(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        width: u32,
        height: u32,
        usage: wgpu::TextureUsages,
        label: &str,
    ) -> (wgpu::Texture, wgpu::TextureView) {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: width.max(1),
                height: height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        });
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        (tex, view)
    }

    fn make_bg(
        &self,
        device: &wgpu::Device,
        view: &wgpu::TextureView,
        label: &str,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &self.bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &self.uniform_buf,
                        offset: 0,
                        size: NonZeroU64::new(std::mem::size_of::<KawaseUniforms>() as u64),
                    }),
                },
            ],
        })
    }

    fn ensure_targets(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        if self
            .targets
            .as_ref()
            .is_some_and(|t| t.width == width && t.height == height)
        {
            return;
        }
        let hw = (width / 2).max(1);
        let hh = (height / 2).max(1);
        let qw = (width / 4).max(1);
        let qh = (height / 4).max(1);

        let (full_src, full_view) = Self::create_tex(
            device,
            self.format,
            width,
            height,
            wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
            "kawase_full_src",
        );
        let (half_tex, half_view) = Self::create_tex(
            device,
            self.format,
            hw,
            hh,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            "kawase_half",
        );
        let (quarter_tex, quarter_view) = Self::create_tex(
            device,
            self.format,
            qw,
            qh,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            "kawase_quarter",
        );

        let bg_down1 = self.make_bg(device, &full_view, "kawase_bg_down1");
        let bg_down2 = self.make_bg(device, &half_view, "kawase_bg_down2");
        let bg_up1 = self.make_bg(device, &quarter_view, "kawase_bg_up1");
        let bg_up2 = self.make_bg(device, &half_view, "kawase_bg_up2");

        self.targets = Some(BlurTargets {
            width,
            height,
            full_src,
            half_tex,
            quarter_tex,
            full_view,
            half_view,
            quarter_view,
            bg_down1,
            bg_down2,
            bg_up1,
            bg_up2,
        });
    }
}

impl Pipeline for KawasePipeline {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("kawase_blur_wgsl"),
            source: wgpu::ShaderSource::Wgsl(KAWASE_WGSL.into()),
        });

        let uniform_size = std::mem::size_of::<KawaseUniforms>();
        let align = device.limits().min_uniform_buffer_offset_alignment.max(1) as usize;
        let uniform_stride = uniform_size.div_ceil(align) * align;

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("kawase_bgl"),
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
                        has_dynamic_offset: true,
                        min_binding_size: NonZeroU64::new(uniform_size as u64),
                    },
                    count: None,
                },
            ],
        });

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("kawase_layout"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });

        let make_pipe = |entry: &str, blend: Option<wgpu::BlendState>, label: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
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
                    entry_point: Some(entry),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };

        let down_pipeline = make_pipe("fs_downsample", None, "kawase_down_pipeline");
        let up_pipeline = make_pipe("fs_upsample", None, "kawase_up_pipeline");
        let up_blend_pipeline = make_pipe(
            "fs_upsample",
            Some(wgpu::BlendState::ALPHA_BLENDING),
            "kawase_up_blend_pipeline",
        );

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("kawase_linear_sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });

        let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("kawase_uniform_ring"),
            size: (MAX_SLOTS * 4 * uniform_stride) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            format,
            bgl,
            sampler,
            down_pipeline,
            up_pipeline,
            up_blend_pipeline,
            uniform_buf,
            uniform_stride,
            next_slot: 0,
            targets: None,
        }
    }
}

#[derive(Debug)]
struct KawaseBlurPrimitive {
    strength: f32,
    light: bool,
    rounded_radius: Option<f32>,
    slot: AtomicUsize,
}

impl Primitive for KawaseBlurPrimitive {
    type Pipeline = KawasePipeline;

    fn prepare(
        &self,
        pipeline: &mut Self::Pipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        viewport: &Viewport,
    ) {
        let w = viewport.physical_width();
        let h = viewport.physical_height();
        if w < 4 || h < 4 || self.strength <= 0.002 {
            self.slot.store(usize::MAX, Ordering::Relaxed);
            return;
        }
        pipeline.ensure_targets(device, w, h);

        let slot_idx = pipeline.next_slot % MAX_SLOTS;
        pipeline.next_slot = pipeline.next_slot.wrapping_add(1);
        self.slot.store(slot_idx, Ordering::Relaxed);

        let hw = (w / 2).max(1) as f32;
        let hh = (h / 2).max(1) as f32;
        let qw = (w / 4).max(1) as f32;
        let qh = (h / 4).max(1) as f32;
        let scale = viewport.scale_factor();
        let s = self.strength.clamp(0.0, 1.0);

        let offset = 0.5 + s * 1.9;
        let base_scrim = if self.light {
            [0.95_f32, 0.94, 0.92]
        } else {
            [0.06_f32, 0.07, 0.08]
        };
        let scrim_rgb = if let Some((left_hex, _)) =
            corevia_core::season::active_season().backdrop_tint_hexes()
        {
            let tr = ((left_hex >> 16) & 0xff) as f32 / 255.0;
            let tg = ((left_hex >> 8) & 0xff) as f32 / 255.0;
            let tb = (left_hex & 0xff) as f32 / 255.0;
            let k = if self.light { 0.06 } else { 0.14 };
            [
                base_scrim[0] + (tr - base_scrim[0]) * k,
                base_scrim[1] + (tg - base_scrim[1]) * k,
                base_scrim[2] + (tb - base_scrim[2]) * k,
                1.0,
            ]
        } else {
            [base_scrim[0], base_scrim[1], base_scrim[2], 1.0]
        };
        let scrim_alpha = if self.rounded_radius.is_some() {
            if self.light { 0.34 } else { 0.38 }
        } else if self.light {
            0.28
        } else {
            0.44
        };

        let zero_rect = [0.0; 4];
        let zero_sdf = [0.0; 4];
        let (final_rect, final_sdf) = if let Some(rad) = self.rounded_radius {
            (
                [
                    bounds.x * scale,
                    bounds.y * scale,
                    bounds.width * scale,
                    bounds.height * scale,
                ],
                [rad * scale, 1.0, s, 0.0],
            )
        } else {
            (zero_rect, [0.0, 0.0, s, 1.0])
        };

        let d1 = KawaseUniforms {
            texel_size: [1.0 / w as f32, 1.0 / h as f32],
            offset,
            scrim_alpha: 0.0,
            scrim_rgb,
            rect: zero_rect,
            sdf_params: zero_sdf,
        };
        let d2 = KawaseUniforms {
            texel_size: [1.0 / hw, 1.0 / hh],
            offset,
            scrim_alpha: 0.0,
            scrim_rgb,
            rect: zero_rect,
            sdf_params: zero_sdf,
        };
        let u1 = KawaseUniforms {
            texel_size: [1.0 / qw, 1.0 / qh],
            offset,
            scrim_alpha: 0.0,
            scrim_rgb,
            rect: zero_rect,
            sdf_params: zero_sdf,
        };
        let u2 = KawaseUniforms {
            texel_size: [1.0 / hw, 1.0 / hh],
            offset,
            scrim_alpha,
            scrim_rgb,
            rect: final_rect,
            sdf_params: final_sdf,
        };

        let stride = pipeline.uniform_stride;
        let base = slot_idx * 4 * stride;
        queue.write_buffer(&pipeline.uniform_buf, base as u64, d1.as_bytes());
        queue.write_buffer(&pipeline.uniform_buf, (base + stride) as u64, d2.as_bytes());
        queue.write_buffer(
            &pipeline.uniform_buf,
            (base + 2 * stride) as u64,
            u1.as_bytes(),
        );
        queue.write_buffer(
            &pipeline.uniform_buf,
            (base + 3 * stride) as u64,
            u2.as_bytes(),
        );
    }

    fn render(
        &self,
        pipeline: &Self::Pipeline,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        _clip_bounds: &Rectangle<u32>,
    ) {
        let slot_idx = self.slot.load(Ordering::Relaxed);
        if self.strength <= 0.002 || slot_idx >= MAX_SLOTS {
            return;
        }
        let Some(t) = pipeline.targets.as_ref() else {
            return;
        };
        let src_tex = target.texture();
        if src_tex.width() != t.width || src_tex.height() != t.height {
            return;
        }

        // 1. Copy rendered UI behind the modal/popover into full_src (pure GPU VRAM blit)
        encoder.copy_texture_to_texture(
            src_tex.as_image_copy(),
            t.full_src.as_image_copy(),
            wgpu::Extent3d {
                width: t.width,
                height: t.height,
                depth_or_array_layers: 1,
            },
        );

        let run_pass = |encoder: &mut wgpu::CommandEncoder,
                        dst: &wgpu::TextureView,
                        pipe: &wgpu::RenderPipeline,
                        bg: &wgpu::BindGroup,
                        dyn_offset: u32,
                        label: &str| {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(label),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: dst,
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
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, bg, &[dyn_offset]);
            pass.draw(0..3, 0..1);
        };

        let stride = pipeline.uniform_stride as u32;
        let base = (slot_idx * 4 * pipeline.uniform_stride) as u32;

        let _ = (&t.full_view, &t.half_tex, &t.quarter_tex);
        run_pass(
            encoder,
            &t.half_view,
            &pipeline.down_pipeline,
            &t.bg_down1,
            base,
            "kawase_down1",
        );
        run_pass(
            encoder,
            &t.quarter_view,
            &pipeline.down_pipeline,
            &t.bg_down2,
            base + stride,
            "kawase_down2",
        );
        run_pass(
            encoder,
            &t.half_view,
            &pipeline.up_pipeline,
            &t.bg_up1,
            base + 2 * stride,
            "kawase_up1",
        );
        run_pass(
            encoder,
            target,
            &pipeline.up_blend_pipeline,
            &t.bg_up2,
            base + 3 * stride,
            "kawase_up2",
        );
    }
}

struct KawaseProgram {
    strength: f32,
    light: bool,
    rounded_radius: Option<f32>,
}

impl<M> shader::Program<M> for KawaseProgram {
    type State = ();
    type Primitive = KawaseBlurPrimitive;

    fn draw(&self, _state: &Self::State, _cursor: mouse::Cursor, _bounds: Rectangle) -> Self::Primitive {
        KawaseBlurPrimitive {
            strength: self.strength,
            light: self.light,
            rounded_radius: self.rounded_radius,
            slot: AtomicUsize::new(usize::MAX),
        }
    }
}

/// Renders a full-window GPU Dual Kawase Blur backdrop with animated blur radius and scrim tint.
pub fn view<'a, M: 'a>(strength: f32) -> Element<'a, M> {
    iced::widget::shader(KawaseProgram {
        strength: strength.clamp(0.0, 1.0),
        light: is_light(),
        rounded_radius: None,
    })
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// Renders a rounded-rectangle SDF Dual Kawase frosted-glass blur panel for sidebars and glass surfaces.
pub fn frosted_panel<'a, M: 'a>(strength: f32, radius: f32) -> Element<'a, M> {
    iced::widget::shader(KawaseProgram {
        strength: strength.clamp(0.0, 1.0),
        light: is_light(),
        rounded_radius: Some(radius),
    })
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// Wraps any `Element` (including `Length::Shrink` popovers) with a Dual Kawase frosted-glass
/// backdrop matched to the child's exact measured bounds and rounded corner radius.
pub fn frosted_glass<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    strength: f32,
    radius: f32,
) -> Element<'a, M> {
    Element::new(FrostedGlass {
        blur: frosted_panel(strength, radius),
        content: content.into(),
    })
}

struct FrostedGlass<'a, M> {
    blur: Element<'a, M>,
    content: Element<'a, M>,
}

impl<'a, M> Widget<M, iced::Theme, iced::Renderer> for FrostedGlass<'a, M> {
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.blur), Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&[&self.blur, &self.content]);
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let content_node = self.content.as_widget_mut().layout(
            &mut tree.children[1],
            renderer,
            limits,
        );
        let size = content_node.size();
        let blur_limits = layout::Limits::new(size, size);
        let blur_node = self.blur.as_widget_mut().layout(
            &mut tree.children[0],
            renderer,
            &blur_limits,
        );
        layout::Node::with_children(size, vec![blur_node, content_node])
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let mut children = layout.children();
        if let Some(blur_layout) = children.next() {
            self.blur.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                blur_layout,
                cursor,
                viewport,
            );
        }
        if let Some(content_layout) = children.next() {
            iced::advanced::Renderer::with_layer(renderer, *viewport, |renderer| {
                self.content.as_widget().draw(
                    &tree.children[1],
                    renderer,
                    theme,
                    style,
                    content_layout,
                    cursor,
                    viewport,
                );
            });
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        if let Some(content_layout) = layout.children().nth(1) {
            self.content.as_widget_mut().update(
                &mut tree.children[1],
                event,
                content_layout,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        layout
            .children()
            .nth(1)
            .map(|content_layout| {
                self.content.as_widget().mouse_interaction(
                    &tree.children[1],
                    content_layout,
                    cursor,
                    viewport,
                    renderer,
                )
            })
            .unwrap_or_default()
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        if let Some(content_layout) = layout.children().nth(1) {
            self.content.as_widget_mut().operate(
                &mut tree.children[1],
                content_layout,
                renderer,
                operation,
            );
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: iced::Vector,
    ) -> Option<iced::advanced::overlay::Element<'b, M, iced::Theme, iced::Renderer>> {
        layout.children().nth(1).and_then(|content_layout| {
            self.content.as_widget_mut().overlay(
                &mut tree.children[1],
                content_layout,
                renderer,
                viewport,
                translation,
            )
        })
    }
}
