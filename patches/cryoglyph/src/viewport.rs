use crate::{Cache, Params, Resolution};

use wgpu::{BindGroup, Buffer, BufferDescriptor, BufferUsages, Device, Queue};

use std::mem;
use std::slice;

fn hex_to_vec4(hex: u32) -> [f32; 4] {
    [
        ((hex >> 16) & 0xff) as f32 / 255.0,
        ((hex >> 8) & 0xff) as f32 / 255.0,
        (hex & 0xff) as f32 / 255.0,
        1.0,
    ]
}

#[derive(Debug)]
pub struct Viewport {
    params: Params,
    last_grad_ver: u32,
    last_time_bits: u32,
    params_buffer: Buffer,
    pub(crate) bind_group: BindGroup,
}

impl Viewport {
    pub fn new(device: &Device, cache: &Cache) -> Self {
        let (ver, c0, c1, c2, time_s) = crate::current_text_gradient();
        let mut grad_c0 = hex_to_vec4(c0);
        grad_c0[3] = time_s;
        let params = Params {
            screen_resolution: Resolution {
                width: 0,
                height: 0,
            },
            _pad: [0, 0],
            grad_c0,
            grad_c1: hex_to_vec4(c1),
            grad_c2: hex_to_vec4(c2),
        };

        let params_buffer = device.create_buffer(&BufferDescriptor {
            label: Some("glyphon params"),
            size: mem::size_of::<Params>() as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let bind_group = cache.create_uniforms_bind_group(device, &params_buffer);

        Self {
            params,
            last_grad_ver: ver,
            last_time_bits: time_s.to_bits(),
            params_buffer,
            bind_group,
        }
    }

    pub fn update(&mut self, queue: &Queue, resolution: Resolution) {
        let (ver, c0, c1, c2, time_s) = crate::current_text_gradient();
        let time_bits = time_s.to_bits();
        if self.params.screen_resolution != resolution
            || self.last_grad_ver != ver
            || self.last_time_bits != time_bits
        {
            self.params.screen_resolution = resolution;
            let mut grad_c0 = hex_to_vec4(c0);
            grad_c0[3] = time_s;
            self.params.grad_c0 = grad_c0;
            self.params.grad_c1 = hex_to_vec4(c1);
            self.params.grad_c2 = hex_to_vec4(c2);
            self.last_grad_ver = ver;
            self.last_time_bits = time_bits;

            queue.write_buffer(&self.params_buffer, 0, unsafe {
                slice::from_raw_parts(
                    &self.params as *const Params as *const u8,
                    mem::size_of::<Params>(),
                )
            });
        }
    }

    pub fn resolution(&self) -> Resolution {
        self.params.screen_resolution
    }
}
