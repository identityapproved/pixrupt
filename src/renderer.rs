// SPDX-License-Identifier: GPL-3.0-or-later

use std::collections::HashMap;

use eframe::egui;
use eframe::egui_wgpu;
use eframe::wgpu;

use crate::effects::{Effect, EffectKind};

/// CPU-side image awaiting GPU upload (set when a new image is loaded).
pub struct TextureUpload {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// Size of the shared uniform buffer. One buffer serves every effect; it is
/// sized to the largest uniform struct (channel shift, 32 bytes) rounded up.
/// Each effect writes its own bytes; the shader reads only its struct's worth.
const UNIFORM_BUFFER_SIZE: u64 = 64;

/// The on-screen + offscreen pipeline pair for one effect. Both use the same
/// shader and layout; only the color-target format differs.
struct EffectPipeline {
    onscreen: wgpu::RenderPipeline,
    offscreen: wgpu::RenderPipeline,
}

/// GPU resources built once and stashed in egui's callback type-map.
///
/// Generic over the active effect: one pipeline per [`EffectKind`] (all sharing
/// one bind-group layout, sampler, and uniform buffer). Adding an effect = a
/// WGSL file + a uniform struct + an `EffectKind` variant, not a renderer
/// rewrite.
pub struct RenderResources {
    /// One pipeline pair per effect, keyed by kind.
    pipelines: HashMap<EffectKind, EffectPipeline>,
    bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    uniform_buffer: wgpu::Buffer,
    /// Rebuilt whenever a new image is uploaded.
    bind_group: Option<wgpu::BindGroup>,
}

/// Texture format used for offscreen PNG rendering. Rgba8 (not the surface's
/// possibly-BGRA format) so the readback bytes map straight to an RGBA PNG with
/// no channel swizzle. sRGB so the encoded bytes match the on-screen preview.
pub const SAVE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// Build the effect render pipeline for a given color-target format. Same
/// fullscreen-triangle entry points and layout; only the target format differs
/// between the on-screen and offscreen variants.
fn build_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    label: &str,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    })
}

impl RenderResources {
    pub fn new(device: &wgpu::Device, target_format: wgpu::TextureFormat) -> Self {
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("pixrupt.bind_group_layout"),
            entries: &[
                // 0: uniform buffer
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // 1: sampled texture
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                // 2: sampler
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("pixrupt.pipeline_layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        // Build a pipeline pair per effect from its WGSL source.
        let mut pipelines = HashMap::new();
        for kind in EffectKind::ALL {
            let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(kind.label()),
                source: wgpu::ShaderSource::Wgsl(kind.shader_source().into()),
            });
            let onscreen = build_pipeline(
                device,
                &pipeline_layout,
                &shader,
                target_format,
                "pixrupt.pipeline",
            );
            let offscreen = build_pipeline(
                device,
                &pipeline_layout,
                &shader,
                SAVE_FORMAT,
                "pixrupt.offscreen_pipeline",
            );
            pipelines.insert(
                kind,
                EffectPipeline {
                    onscreen,
                    offscreen,
                },
            );
        }

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("pixrupt.sampler"),
            // Repeat so effect offsets that push past the image edge wrap around
            // (cyclic glitch) rather than smearing the border pixel.
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pixrupt.uniforms"),
            size: UNIFORM_BUFFER_SIZE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            pipelines,
            bind_group_layout,
            sampler,
            uniform_buffer,
            bind_group: None,
        }
    }

    /// Render the loaded image through the given effect into an offscreen
    /// texture at its native resolution and read it back as tightly-packed
    /// RGBA8 bytes (`width * height * 4`), ready to encode as PNG.
    ///
    /// Returns `Err` if no image is loaded. Blocks on GPU readback.
    pub fn render_to_rgba(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        width: u32,
        height: u32,
        effect: Effect,
    ) -> Result<Vec<u8>, String> {
        let bind_group = self.bind_group.as_ref().ok_or("no image loaded to save")?;
        let pipeline = &self
            .pipelines
            .get(&effect.kind())
            .ok_or("effect pipeline missing")?
            .offscreen;

        // Render with the requested effect params (same as the live preview).
        queue.write_buffer(&self.uniform_buffer, 0, effect.uniform_bytes());

        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("pixrupt.save_target"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: SAVE_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());

        // copy_texture_to_buffer requires bytes_per_row to be a multiple of 256,
        // so the readback buffer is padded; the padding is stripped after map.
        let unpadded_bpr = width * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT; // 256
        let padded_bpr = unpadded_bpr.div_ceil(align) * align;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pixrupt.save_readback"),
            size: (padded_bpr * height) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("pixrupt.save"),
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("pixrupt.save_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &target,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bpr),
                    rows_per_image: Some(height),
                },
            },
            size,
        );
        queue.submit([encoder.finish()]);

        // Map the readback buffer and block until the GPU is done.
        let slice = buffer.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        device.poll(wgpu::Maintain::Wait);
        rx.recv()
            .map_err(|e| format!("readback channel dropped: {e}"))?
            .map_err(|e| format!("buffer map failed: {e:?}"))?;

        // Strip the per-row padding into a tightly-packed RGBA buffer.
        let data = slice.get_mapped_range();
        let row = unpadded_bpr as usize;
        let mut rgba = Vec::with_capacity(row * height as usize);
        for y in 0..height as usize {
            let start = y * padded_bpr as usize;
            rgba.extend_from_slice(&data[start..start + row]);
        }
        drop(data);
        buffer.unmap();
        Ok(rgba)
    }

    /// Upload a new image and rebuild the bind group around it.
    /// `pub(crate)` so the golden-image harness can feed it a fixture directly.
    pub(crate) fn upload_texture(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        up: &TextureUpload,
    ) {
        let size = wgpu::Extent3d {
            width: up.width,
            height: up.height,
            depth_or_array_layers: 1,
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("pixrupt.image"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &up.rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * up.width),
                rows_per_image: Some(up.height),
            },
            size,
        );

        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.bind_group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("pixrupt.bind_group"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniform_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        }));
    }
}

/// Per-frame paint callback: writes uniforms, optionally (re)uploads the image,
/// then draws the fullscreen triangle through the active effect's shader.
pub struct EffectCallback {
    pub effect: Effect,
    pub upload: Option<TextureUpload>,
}

impl egui_wgpu::CallbackTrait for EffectCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen: &egui_wgpu::ScreenDescriptor,
        _encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let res: &mut RenderResources = resources.get_mut().unwrap();
        queue.write_buffer(&res.uniform_buffer, 0, self.effect.uniform_bytes());
        if let Some(up) = &self.upload {
            res.upload_texture(device, queue, up);
        }
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::epaint::PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        let res: &RenderResources = resources.get().unwrap();
        if let (Some(bind_group), Some(pipeline)) =
            (&res.bind_group, res.pipelines.get(&self.effect.kind()))
        {
            render_pass.set_pipeline(&pipeline.onscreen);
            render_pass.set_bind_group(0, bind_group, &[]);
            render_pass.draw(0..3, 0..1);
        }
    }
}

/// Placeholder image until the user loads one: gradient + checkerboard so the
/// effects are visible.
pub fn default_image(w: u32, h: u32) -> Vec<u8> {
    let mut buf = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let checker = ((x / 32 + y / 32) % 2) as u8;
            let r = (x * 255 / w) as u8;
            let g = (y * 255 / h) as u8;
            let b = if checker == 0 { 200 } else { 60 };
            buf.extend_from_slice(&[r, g, b, 255]);
        }
    }
    buf
}

#[cfg(test)]
mod tests {
    use super::*;
    use wgpu::naga;

    /// Every effect's WGSL must parse and pass naga validation, including the
    /// uniform address-space layout rules. This catches a malformed shader (or
    /// a uniform struct that doesn't match its WGSL block) without needing a
    /// GPU/display — pipeline creation would otherwise be the first check.
    #[test]
    fn all_shaders_validate() {
        let mut validator = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        );
        for kind in EffectKind::ALL {
            let module = naga::front::wgsl::parse_str(kind.shader_source())
                .unwrap_or_else(|e| panic!("{} failed to parse: {e}", kind.label()));
            validator
                .validate(&module)
                .unwrap_or_else(|e| panic!("{} failed validation: {e}", kind.label()));
        }
    }
}
