// SPDX-License-Identifier: GPL-3.0-or-later
//! GPU renderer with wgpu compute shaders.

use std::sync::mpsc;

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use super::{RenderError, Renderer, flood_steps};
use crate::motion::{MotionParams, Particles};

/// WGSL source of the render shader.
pub const SHADER: &str = include_str!("shaders/render.wgsl");

const WORKGROUP: u32 = 256;
const MAX_GROUPS_PER_DIM: u32 = 65_535;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuParams {
    width: u32,
    height: u32,
    count: u32,
    easing: u32,
    t: f32,
    stagger: f32,
    swirl: f32,
    inv_noise_scale: f32,
    noise_seed: u32,
    _pad: [u32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuStep {
    step: i32,
    _pad: [u32; 3],
}

/// Renders frames with wgpu compute shaders.
pub struct GpuRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter_name: String,
    params: GpuParams,
    params_buffer: wgpu::Buffer,
    pipelines: Pipelines,
    /// Bind group 0 with cells A as input and B as output, and the reverse.
    groups: [wgpu::BindGroup; 2],
    steps: Vec<wgpu::BindGroup>,
    positions: wgpu::Buffer,
    frame: wgpu::Buffer,
    readback: wgpu::Buffer,
    frame_bytes: u64,
}

struct Pipelines {
    clear: wgpu::ComputePipeline,
    place: wgpu::ComputePipeline,
    place_given: wgpu::ComputePipeline,
    claim: wgpu::ComputePipeline,
    flood: wgpu::ComputePipeline,
    shade: wgpu::ComputePipeline,
}

/// Splits a 1D dispatch into x and y workgroup counts within the per-dimension limit.
fn workgroups(items: u32) -> (u32, u32) {
    let groups = items.div_ceil(WORKGROUP);
    if groups <= MAX_GROUPS_PER_DIM {
        (groups, 1)
    } else {
        let y = groups.div_ceil(MAX_GROUPS_PER_DIM);
        (groups.div_ceil(y), y)
    }
}

fn storage_entry(binding: u32, read_only: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn uniform_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

impl GpuRenderer {
    /// Requests a GPU adapter and uploads the particles.
    pub fn new(particles: &Particles, motion: MotionParams) -> Result<Self, RenderError> {
        pollster::block_on(Self::new_async(particles, motion))
    }

    async fn new_async(particles: &Particles, motion: MotionParams) -> Result<Self, RenderError> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::PRIMARY,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                ..Default::default()
            })
            .await
            .map_err(|_| RenderError::NoAdapter)?;
        let info = adapter.get_info();
        if info.device_type == wgpu::DeviceType::Cpu {
            // A software rasteriser is slower than the CPU renderer.
            return Err(RenderError::NoAdapter);
        }

        let size = particles.size;
        let cells = size.len() as u64;
        let largest_buffer = cells * 8;
        let adapter_limits = adapter.limits();
        if largest_buffer > adapter_limits.max_storage_buffer_binding_size {
            return Err(RenderError::Gpu(format!(
                "the adapter '{}' cannot bind buffers of {largest_buffer} bytes",
                info.name
            )));
        }
        let required_limits = wgpu::Limits {
            max_storage_buffer_binding_size: adapter_limits.max_storage_buffer_binding_size,
            max_buffer_size: adapter_limits.max_buffer_size,
            ..wgpu::Limits::default()
        };
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("everyone"),
                required_limits,
                ..Default::default()
            })
            .await
            .map_err(|e| RenderError::Gpu(e.to_string()))?;

        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("render.wgsl"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });

        let layout0 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("frame data"),
            entries: &[
                uniform_entry(0),
                storage_entry(1, true),
                storage_entry(2, true),
                storage_entry(3, true),
                storage_entry(4, true),
                storage_entry(5, false),
                storage_entry(6, false),
                storage_entry(7, false),
                storage_entry(8, false),
            ],
        });
        let layout1 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("flood step"),
            entries: &[uniform_entry(0)],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("render"),
            bind_group_layouts: &[Some(&layout0), Some(&layout1)],
            immediate_size: 0,
        });
        let pipeline = |entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&pipeline_layout),
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let pipelines = Pipelines {
            clear: pipeline("clear"),
            place: pipeline("place"),
            place_given: pipeline("place_given"),
            claim: pipeline("claim"),
            flood: pipeline("flood"),
            shade: pipeline("shade"),
        };

        let storage = |label: &str, contents: &[u8]| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage: wgpu::BufferUsages::STORAGE,
            })
        };
        let starts = storage("starts", bytemuck::cast_slice(&particles.start));
        let ends = storage("ends", bytemuck::cast_slice(&particles.end));
        let delays = storage("delays", bytemuck::cast_slice(&particles.delay));
        let colors = storage("colors", bytemuck::cast_slice(&particles.color));
        let empty = |label: &str, bytes: u64, usage: wgpu::BufferUsages| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: bytes,
                usage,
                mapped_at_creation: false,
            })
        };
        let positions = empty(
            "positions",
            cells.max(particles.len() as u64) * 8,
            wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        );
        let cells_a = empty("cells a", cells * 4, wgpu::BufferUsages::STORAGE);
        let cells_b = empty("cells b", cells * 4, wgpu::BufferUsages::STORAGE);
        let frame_bytes = cells * 4;
        let frame = empty(
            "frame",
            frame_bytes,
            wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        );
        let readback = empty(
            "readback",
            frame_bytes,
            wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        );

        let params = GpuParams {
            width: size.width,
            height: size.height,
            count: particles.len() as u32,
            easing: motion.easing,
            t: 0.0,
            stagger: motion.stagger,
            swirl: motion.swirl,
            inv_noise_scale: motion.inv_noise_scale,
            noise_seed: motion.noise_seed,
            _pad: [0; 3],
        };
        let params_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("params"),
            contents: bytemuck::bytes_of(&params),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let group = |cells_in: &wgpu::Buffer, cells_out: &wgpu::Buffer| {
            let buffers = [
                &params_buffer,
                &starts,
                &ends,
                &delays,
                &colors,
                &positions,
                cells_in,
                cells_out,
                &frame,
            ];
            let entries: Vec<wgpu::BindGroupEntry> = buffers
                .iter()
                .enumerate()
                .map(|(i, b)| wgpu::BindGroupEntry {
                    binding: i as u32,
                    resource: b.as_entire_binding(),
                })
                .collect();
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("frame data"),
                layout: &layout0,
                entries: &entries,
            })
        };
        let groups = [group(&cells_a, &cells_b), group(&cells_b, &cells_a)];

        let steps = flood_steps(size.width, size.height)
            .into_iter()
            .map(|step| {
                let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("flood step"),
                    contents: bytemuck::bytes_of(&GpuStep {
                        step: step as i32,
                        _pad: [0; 3],
                    }),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("flood step"),
                    layout: &layout1,
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: buffer.as_entire_binding(),
                    }],
                })
            })
            .collect();

        Ok(Self {
            device,
            queue,
            adapter_name: format!("{} ({:?})", info.name, info.backend),
            params,
            params_buffer,
            pipelines,
            groups,
            steps,
            positions,
            frame,
            readback,
            frame_bytes,
        })
    }
}

impl GpuRenderer {
    /// Runs all passes with the current parameters and reads the frame back.
    ///
    /// With `given` the positions buffer already holds the positions; otherwise the
    /// flow motion computes them.
    fn draw(&mut self, given: bool, out: &mut [u8]) -> Result<(), RenderError> {
        self.queue
            .write_buffer(&self.params_buffer, 0, bytemuck::bytes_of(&self.params));

        let cells = self.params.width * self.params.height;
        let (cx, cy) = workgroups(cells);
        let (px, py) = workgroups(self.params.count);
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame"),
            });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("frame"),
                timestamp_writes: None,
            });
            // Group 1 is unused by these entry points but must be bound for the shared layout.
            pass.set_bind_group(1, &self.steps[0], &[]);
            pass.set_bind_group(0, &self.groups[0], &[]);
            pass.set_pipeline(&self.pipelines.clear);
            pass.dispatch_workgroups(cx, cy, 1);
            pass.set_pipeline(if given {
                &self.pipelines.place_given
            } else {
                &self.pipelines.place
            });
            pass.dispatch_workgroups(px, py, 1);
            pass.set_pipeline(&self.pipelines.claim);
            pass.dispatch_workgroups(px, py, 1);
            pass.set_pipeline(&self.pipelines.flood);
            let mut current = 0;
            for step in &self.steps {
                pass.set_bind_group(0, &self.groups[current], &[]);
                pass.set_bind_group(1, step, &[]);
                pass.dispatch_workgroups(cx, cy, 1);
                current = 1 - current;
            }
            pass.set_bind_group(0, &self.groups[current], &[]);
            pass.set_bind_group(1, &self.steps[0], &[]);
            pass.set_pipeline(&self.pipelines.shade);
            pass.dispatch_workgroups(cx, cy, 1);
        }
        encoder.copy_buffer_to_buffer(&self.frame, 0, &self.readback, 0, self.frame_bytes);
        self.queue.submit([encoder.finish()]);

        let (tx, rx) = mpsc::channel();
        self.readback
            .map_async(wgpu::MapMode::Read, .., move |result| {
                let _ = tx.send(result);
            });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| RenderError::Gpu(e.to_string()))?;
        rx.recv()
            .map_err(|e| RenderError::Gpu(e.to_string()))?
            .map_err(|e| RenderError::Gpu(e.to_string()))?;
        {
            let view = self
                .readback
                .get_mapped_range(..)
                .map_err(|e| RenderError::Gpu(e.to_string()))?;
            out.copy_from_slice(&view);
        }
        self.readback.unmap();
        Ok(())
    }
}

impl Renderer for GpuRenderer {
    fn render(&mut self, t: f32, out: &mut [u8]) -> Result<(), RenderError> {
        self.params.t = t;
        self.draw(false, out)
    }

    fn render_positions(
        &mut self,
        positions: &[[f32; 2]],
        out: &mut [u8],
    ) -> Result<(), RenderError> {
        assert_eq!(
            positions.len(),
            self.params.count as usize,
            "one position per particle"
        );
        self.queue
            .write_buffer(&self.positions, 0, bytemuck::cast_slice(positions));
        self.draw(true, out)
    }

    fn description(&self) -> String {
        format!("GPU {}", self.adapter_name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shader_is_valid_wgsl() {
        let module = naga::front::wgsl::parse_str(SHADER).expect("WGSL parses");
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .expect("WGSL validates");
    }

    /// Creates a GPU renderer, or returns `None` when no adapter is available and the
    /// environment does not require one.
    fn gpu_or_skip(particles: &Particles, params: MotionParams) -> Option<GpuRenderer> {
        match GpuRenderer::new(particles, params) {
            Ok(renderer) => Some(renderer),
            Err(err) if std::env::var_os("EVERYONE_REQUIRE_GPU").is_none() => {
                eprintln!("skipping GPU test: {err}");
                None
            }
            Err(err) => panic!("EVERYONE_REQUIRE_GPU is set but the GPU is unavailable: {err}"),
        }
    }

    #[test]
    fn backends_agree() {
        use crate::assign::Assignment;
        use crate::mapping::Mapping;
        use crate::motion::MotionOptions;
        use crate::render::cpu::CpuRenderer;
        use crate::rng::SplitMix64;
        use image::{Rgb, RgbImage};

        let (w, h) = (160u32, 90u32);
        let mut rng = SplitMix64::new(11);
        let source = RgbImage::from_fn(w, h, |_, _| {
            let v = rng.next_u64();
            Rgb([v as u8, (v >> 8) as u8, (v >> 16) as u8])
        });
        let mut perm: Vec<u32> = (0..w * h).collect();
        for i in (1..perm.len()).rev() {
            let j = (rng.next_u64() % (i as u64 + 1)) as usize;
            perm.swap(i, j);
        }
        let mapping = Mapping::new(source, Assignment(perm));
        let options = MotionOptions::default();
        let particles = Particles::new(&mapping, &options, mapping.size);
        let params = MotionParams::new(&options, mapping.size);
        let Some(mut gpu) = gpu_or_skip(&particles, params) else {
            return;
        };
        let mut cpu = CpuRenderer::new(particles, params);
        let bytes = mapping.size.len() * 4;
        let (mut a, mut b) = (vec![0u8; bytes], vec![0u8; bytes]);
        for t in [0.0, 0.25, 0.5, 0.75, 1.0] {
            gpu.render(t, &mut a).unwrap();
            cpu.render(t, &mut b).unwrap();
            let differing = a
                .as_chunks::<4>()
                .0
                .iter()
                .zip(b.as_chunks::<4>().0)
                .filter(|(p, q)| p != q)
                .count();
            if t == 0.0 || t == 1.0 {
                assert_eq!(differing, 0, "t = {t}");
            } else {
                let share = differing as f64 / mapping.size.len() as f64;
                assert!(share <= 0.005, "t = {t}: {share} of the pixels differ");
            }
        }
    }

    #[test]
    fn backends_agree_on_swarm_frames_with_cells() {
        use crate::assign::Assignment;
        use crate::mapping::Mapping;
        use crate::motion::MotionOptions;
        use crate::prepare::Size;
        use crate::render::cpu::CpuRenderer;
        use crate::swarm;
        use image::{Rgb, RgbImage};

        let (w, h) = (40u32, 24u32);
        let source = RgbImage::from_fn(w, h, |x, y| Rgb([(x * 6) as u8, (y * 10) as u8, 77]));
        let mapping = Mapping::new(source, Assignment((0..w * h).rev().collect()));
        let size = Size::new(160, 96).unwrap();
        let options = MotionOptions::default();
        let particles = Particles::new(&mapping, &options, size);
        let params = MotionParams::new(&options, size);
        let trajectory = swarm::simulate(&particles, 20, 0, |_| {}).unwrap();
        let Some(mut gpu) = gpu_or_skip(&particles, params) else {
            return;
        };
        let mut cpu = CpuRenderer::new(particles, params);
        let bytes = size.len() * 4;
        let (mut a, mut b) = (vec![0u8; bytes], vec![0u8; bytes]);
        for frame in [0, 5, 10, 15, 19] {
            let positions = trajectory.positions(frame);
            gpu.render_positions(positions, &mut a).unwrap();
            cpu.render_positions(positions, &mut b).unwrap();
            let differing = a
                .as_chunks::<4>()
                .0
                .iter()
                .zip(b.as_chunks::<4>().0)
                .filter(|(p, q)| p != q)
                .count();
            if frame == 0 || frame == 19 {
                assert_eq!(differing, 0, "frame {frame}");
            } else {
                let share = differing as f64 / size.len() as f64;
                assert!(
                    share <= 0.005,
                    "frame {frame}: {share} of the pixels differ"
                );
            }
        }
    }

    #[test]
    fn workgroups_stay_within_limits() {
        assert_eq!(workgroups(256), (1, 1));
        assert_eq!(workgroups(1920 * 1080), (8100, 1));
        let (x, y) = workgroups(3840 * 2160 * 4);
        assert!(x <= MAX_GROUPS_PER_DIM && x * y * WORKGROUP >= 3840 * 2160 * 4);
    }
}
