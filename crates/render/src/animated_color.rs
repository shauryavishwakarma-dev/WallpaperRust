//! Lightweight animated color & cursor-reactive fullscreen triangle renderer
//! for Phase 1 desktop-host verification and low-power benchmarking.

use std::mem::size_of;

use crate::context::GpuContext;
use crate::error::{RenderError, Result, SurfaceAcquireFailure};

const ANIMATED_COLOR_WGSL: &str = r#"
struct Uniforms {
    time_and_aspect: vec4<f32>, // x = time_sec, y = aspect, z = cursor_x (0..1), w = cursor_y (0..1)
    tint: vec4<f32>,            // rgb = per-monitor subtle hue shift, w = cursor_active
};

@group(0) @binding(0)
var<uniform> u: Uniforms;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> VsOut {
    // Fullscreen triangle (no vertex buffer needed).
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(-1.0,  1.0),
        vec2<f32>( 3.0,  1.0),
    );
    let p = positions[idx];
    var out: VsOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let t = u.time_and_aspect.x * 0.35;
    let uv = in.uv;

    // Smooth low-frequency procedural aurora gradient.
    let wave = 0.5 + 0.5 * sin(uv.x * 3.0 + t + u.tint.x * 2.0);
    let wave2 = 0.5 + 0.5 * cos(uv.y * 2.5 - t * 0.8 + u.tint.y * 2.0);

    let c1 = vec3<f32>(0.05, 0.10, 0.22);
    let c2 = vec3<f32>(0.08, 0.34, 0.48);
    let c3 = vec3<f32>(0.24, 0.14, 0.38);

    var color = mix(c1, c2, wave);
    color = mix(color, c3, wave2 * 0.55);

    // Subtle cursor glow when cursor is on this monitor.
    if (u.tint.w > 0.5) {
        let aspect = u.time_and_aspect.y;
        let delta = vec2<f32>((uv.x - u.time_and_aspect.z) * aspect, uv.y - u.time_and_aspect.w);
        let dist = length(delta);
        let glow = exp(-dist * dist * 16.0) * 0.28;
        color += vec3<f32>(0.35, 0.75, 1.0) * glow;
    }

    return vec4<f32>(color, 1.0);
}
"#;

#[repr(C)]
#[derive(Debug, Clone, Copy)]
struct AnimatedUniforms {
    time_and_aspect: [f32; 4],
    tint: [f32; 4],
}

impl AnimatedUniforms {
    fn as_bytes(&self) -> &[u8] {
        // SAFETY: `AnimatedUniforms` is `#[repr(C)]` containing strictly `[f32; 4]` arrays
        // with no padding bytes or uninitialized memory.
        unsafe {
            std::slice::from_raw_parts(std::ptr::from_ref(self).cast::<u8>(), size_of::<Self>())
        }
    }
}

/// Shared render pipeline for the Phase 1 animated color wallpaper.
pub struct AnimatedColorPipeline {
    pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    target_format: wgpu::TextureFormat,
}

impl AnimatedColorPipeline {
    /// Compiles the WGSL shader and creates a reusable pipeline for `target_format`.
    #[must_use]
    pub fn new(device: &wgpu::Device, target_format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("animated-color-shader"),
            source: wgpu::ShaderSource::Wgsl(ANIMATED_COLOR_WGSL.into()),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("animated-color-bgl"),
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

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("animated-color-layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("animated-color-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            multiview_mask: None,
            cache: None,
        });

        Self {
            pipeline,
            bind_group_layout,
            target_format,
        }
    }

    /// Returns the surface texture format this pipeline was built for.
    #[must_use]
    pub const fn target_format(&self) -> wgpu::TextureFormat {
        self.target_format
    }

    /// Allocates a small uniform buffer + bind group for one monitor.
    #[must_use]
    pub fn create_monitor_binding(&self, device: &wgpu::Device) -> MonitorUniformBinding {
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("animated-color-uniforms"),
            size: size_of::<AnimatedUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("animated-color-bg"),
            layout: &self.bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        });
        MonitorUniformBinding { buffer, bind_group }
    }
}

/// Per-monitor uniform buffer and bind group.
pub struct MonitorUniformBinding {
    buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

/// Manages one monitor's `wgpu::Surface` and swapchain configuration.
pub struct MonitorSurface {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    binding: MonitorUniformBinding,
    monitor_index: usize,
}

impl MonitorSurface {
    /// Configures `surface` on `gpu` and binds per-monitor uniforms.
    pub fn new(
        gpu: &GpuContext,
        pipeline: &AnimatedColorPipeline,
        surface: wgpu::Surface<'static>,
        width: u32,
        height: u32,
        monitor_index: usize,
    ) -> Result<Self> {
        let config = gpu.build_surface_config(&surface, width, height)?;
        surface.configure(gpu.device(), &config);
        let binding = pipeline.create_monitor_binding(gpu.device());
        Ok(Self {
            surface,
            config,
            binding,
            monitor_index,
        })
    }

    /// Reconfigures the swapchain after a resize or DPI change.
    pub fn resize(&mut self, gpu: &GpuContext, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if self.config.width == w && self.config.height == h {
            return;
        }
        self.config.width = w;
        self.config.height = h;
        self.surface.configure(gpu.device(), &self.config);
    }

    /// Reconfigures the swapchain with its current dimensions (recovery after `Outdated`/`Lost`).
    pub fn reconfigure(&self, gpu: &GpuContext) {
        self.surface.configure(gpu.device(), &self.config);
    }

    /// Returns the active swapchain texture format.
    #[must_use]
    pub const fn format(&self) -> wgpu::TextureFormat {
        self.config.format
    }

    /// Renders one animated frame onto this monitor's swapchain.
    ///
    /// Handles transient `Outdated`/`Lost` swapchains by reconfiguring once automatically.
    pub fn render_animated_frame(
        &self,
        gpu: &GpuContext,
        pipeline: &AnimatedColorPipeline,
        time_sec: f32,
        cursor_norm: Option<(f32, f32)>,
    ) -> Result<()> {
        let (frame, reconfigure_after_present) = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(tex) => (tex, false),
            wgpu::CurrentSurfaceTexture::Suboptimal(tex) => {
                // Present the valid suboptimal texture first, then reconfigure AFTER presenting
                // (calling `surface.configure` before using `tex` destroys `tex` in wgpu!).
                (tex, true)
            }
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.reconfigure(gpu);
                match self.surface.get_current_texture() {
                    wgpu::CurrentSurfaceTexture::Success(tex) => (tex, false),
                    wgpu::CurrentSurfaceTexture::Suboptimal(tex) => (tex, true),
                    wgpu::CurrentSurfaceTexture::Timeout => {
                        return Err(RenderError::SurfaceAcquire(SurfaceAcquireFailure::Timeout));
                    }
                    wgpu::CurrentSurfaceTexture::Occluded => return Ok(()),
                    wgpu::CurrentSurfaceTexture::Outdated => {
                        return Err(RenderError::SurfaceAcquire(SurfaceAcquireFailure::Outdated));
                    }
                    wgpu::CurrentSurfaceTexture::Lost => {
                        return Err(RenderError::SurfaceAcquire(SurfaceAcquireFailure::Lost));
                    }
                    wgpu::CurrentSurfaceTexture::Validation => {
                        return Err(RenderError::SurfaceAcquire(
                            SurfaceAcquireFailure::Validation,
                        ));
                    }
                }
            }
            wgpu::CurrentSurfaceTexture::Occluded => {
                // Occluded surface: skip GPU submission completely to save power!
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Timeout => {
                return Err(RenderError::SurfaceAcquire(SurfaceAcquireFailure::Timeout));
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                return Err(RenderError::SurfaceAcquire(
                    SurfaceAcquireFailure::Validation,
                ));
            }
        };

        let aspect = self.config.width as f32 / self.config.height.max(1) as f32;
        let (cx, cy, active) = match cursor_norm {
            Some((x, y)) => (x, y, 1.0),
            None => (0.5, 0.5, 0.0),
        };
        let phase = self.monitor_index as f32 * 0.9;
        let uniforms = AnimatedUniforms {
            time_and_aspect: [time_sec, aspect, cx, cy],
            tint: [phase, phase * 0.7, 0.0, active],
        };
        gpu.queue()
            .write_buffer(&self.binding.buffer, 0, uniforms.as_bytes());

        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = gpu
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("animated-color-encoder"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("animated-color-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::DontCare(
                            // SAFETY: Fullscreen triangle overwrites every pixel of the render target.
                            unsafe { wgpu::LoadOpDontCare::enabled() },
                        ),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&pipeline.pipeline);
            pass.set_bind_group(0, &self.binding.bind_group, &[]);
            pass.draw(0..3, 0..1);
        }

        gpu.queue().submit(std::iter::once(encoder.finish()));
        gpu.queue().present(frame);
        if reconfigure_after_present {
            self.reconfigure(gpu);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::GpuContextConfig;

    #[test]
    fn headless_wgpu_animated_shader_compiles_and_renders_to_offscreen_texture() {
        let config = GpuContextConfig::default();
        let instance = GpuContext::create_instance(config);
        let gpu = GpuContext::new(instance, None, config)
            .expect("should obtain hardware or WARP wgpu adapter");

        let format = wgpu::TextureFormat::Bgra8UnormSrgb;
        let pipeline = AnimatedColorPipeline::new(gpu.device(), format);
        let binding = pipeline.create_monitor_binding(gpu.device());

        let uniforms = AnimatedUniforms {
            time_and_aspect: [1.0, 16.0 / 9.0, 0.5, 0.5],
            tint: [0.0, 0.0, 0.0, 1.0],
        };
        gpu.queue()
            .write_buffer(&binding.buffer, 0, uniforms.as_bytes());

        let tex = gpu.device().create_texture(&wgpu::TextureDescriptor {
            label: Some("offscreen-test-target"),
            size: wgpu::Extent3d {
                width: 64,
                height: 64,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = gpu
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("headless-test-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&pipeline.pipeline);
            pass.set_bind_group(0, &binding.bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        gpu.queue().submit(std::iter::once(encoder.finish()));
        let _ = gpu.device().poll(wgpu::PollType::wait_indefinitely());
    }
}
