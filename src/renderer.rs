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

/// Size of one effect's uniform slice. Sized to the largest uniform struct
/// (channel shift, 36 bytes) rounded up to a vec4 boundary. Each stack entry
/// writes its own bytes into its slice; the shader reads only its struct's
/// worth.
const UNIFORM_BUFFER_SIZE: u64 = 64;

/// Maximum effects rendered per frame — the uniform buffer holds one aligned
/// slice per entry. The UI enforces its own limit; anything beyond this is
/// truncated defensively.
pub const MAX_STACK: usize = 16;

/// The on-screen + offscreen pipeline pair for one effect. Both use the same
/// shader and layout; only the color-target format differs.
struct EffectPipeline {
    onscreen: wgpu::RenderPipeline,
    offscreen: wgpu::RenderPipeline,
}

/// Per-image GPU targets: the uploaded source plus two ping-pong intermediates
/// at source resolution that the effect stack bounces between. Rebuilt on
/// every image upload.
struct StackTargets {
    /// Samples the uploaded source image (input to pass 0).
    source_bg: wgpu::BindGroup,
    /// Render-target views for the intermediates.
    ping_view: wgpu::TextureView,
    pong_view: wgpu::TextureView,
    /// Sample the intermediates (input to pass i+1 / the final resample).
    ping_bg: wgpu::BindGroup,
    pong_bg: wgpu::BindGroup,
    width: u32,
    height: u32,
}

impl StackTargets {
    /// Render-target view for pass `i` (even passes land in ping, odd in pong).
    fn out_view(&self, i: usize) -> &wgpu::TextureView {
        if i.is_multiple_of(2) {
            &self.ping_view
        } else {
            &self.pong_view
        }
    }

    /// Bind group sampling pass `i`'s output.
    fn out_bg(&self, i: usize) -> &wgpu::BindGroup {
        if i.is_multiple_of(2) {
            &self.ping_bg
        } else {
            &self.pong_bg
        }
    }

    /// Bind group holding the final stack output: the last pass's target, or
    /// the source itself for an empty stack.
    fn final_bg(&self, len: usize) -> &wgpu::BindGroup {
        match len {
            0 => &self.source_bg,
            n => self.out_bg(n - 1),
        }
    }
}

/// GPU resources built once and stashed in egui's callback type-map.
///
/// Generic over the effect stack: one pipeline pair per [`EffectKind`] (all
/// sharing one bind-group layout, sampler, and dynamically-offset uniform
/// buffer). The stack renders by ping-ponging between two intermediate
/// textures at source resolution; the on-screen canvas and the export path
/// both just resample the final intermediate. Adding an effect = a WGSL file
/// + a uniform struct + an `EffectKind` variant, not a renderer rewrite.
pub struct RenderResources {
    /// One pipeline pair per effect, keyed by kind.
    pipelines: HashMap<EffectKind, EffectPipeline>,
    bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// One `UNIFORM_BUFFER_SIZE` slice per stack entry, at `uniform_stride`
    /// spacing (dynamic-offset alignment).
    uniform_buffer: wgpu::Buffer,
    uniform_stride: u32,
    /// Rebuilt whenever a new image is uploaded.
    targets: Option<StackTargets>,
}

/// Texture format used for the intermediates and offscreen export rendering.
/// Rgba8 (not the surface's possibly-BGRA format) so readback bytes map
/// straight to an RGBA PNG with no channel swizzle. sRGB so the encoded bytes
/// match the on-screen preview.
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
                // 0: uniform buffer (one dynamically-offset slice per stack
                // entry, so N passes in one submit each see their own params)
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: wgpu::BufferSize::new(UNIFORM_BUFFER_SIZE),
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

        // Dynamic offsets must be aligned to the device limit (256 on most
        // hardware), so each entry's 64-byte slice sits at a stride apart.
        let uniform_stride = device
            .limits()
            .min_uniform_buffer_offset_alignment
            .max(UNIFORM_BUFFER_SIZE as u32);
        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pixrupt.uniforms"),
            size: uniform_stride as u64 * MAX_STACK as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            pipelines,
            bind_group_layout,
            sampler,
            uniform_buffer,
            uniform_stride,
            targets: None,
        }
    }

    /// Bind group over the shared uniform buffer + sampler and one texture
    /// view. Binding 0 views a single 64-byte slice; the dynamic offset picks
    /// which entry's slice at draw time.
    fn make_bind_group(&self, device: &wgpu::Device, view: &wgpu::TextureView) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("pixrupt.bind_group"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &self.uniform_buffer,
                        offset: 0,
                        size: wgpu::BufferSize::new(UNIFORM_BUFFER_SIZE),
                    }),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        })
    }

    /// Write each stack entry's uniforms into its aligned slice. Distinct
    /// offsets, so one submit serves every pass.
    fn write_uniforms(&self, queue: &wgpu::Queue, effects: &[Effect]) {
        for (i, effect) in effects.iter().enumerate().take(MAX_STACK) {
            queue.write_buffer(
                &self.uniform_buffer,
                i as u64 * self.uniform_stride as u64,
                effect.uniform_bytes(),
            );
        }
    }

    /// Encode the intermediate stack passes: effect `i` samples the previous
    /// output (the source for `i == 0`) and renders into ping/pong alternately
    /// at source resolution. The final output is `targets.final_bg(n)`.
    fn encode_stack(&self, encoder: &mut wgpu::CommandEncoder, effects: &[Effect]) {
        let Some(targets) = &self.targets else {
            return;
        };
        for (i, effect) in effects.iter().enumerate().take(MAX_STACK) {
            let Some(pipeline) = self.pipelines.get(&effect.kind()) else {
                continue;
            };
            let input_bg = if i == 0 {
                &targets.source_bg
            } else {
                targets.out_bg(i - 1)
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("pixrupt.stack_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: targets.out_view(i),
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
            pass.set_pipeline(&pipeline.offscreen);
            pass.set_bind_group(0, input_bg, &[i as u32 * self.uniform_stride]);
            pass.draw(0..3, 0..1);
        }
    }

    /// Render the loaded image through the effect stack at its native
    /// resolution and read it back as tightly-packed RGBA8 bytes
    /// (`width * height * 4`), ready to encode as PNG.
    ///
    /// Returns `Err` if no image is loaded. Blocks on GPU readback.
    pub fn render_to_rgba(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        width: u32,
        height: u32,
        effects: &[Effect],
    ) -> Result<Vec<u8>, String> {
        let targets = self.targets.as_ref().ok_or("no image loaded to save")?;
        if (targets.width, targets.height) != (width, height) {
            return Err("image size does not match the GPU targets".into());
        }
        let identity = &self
            .pipelines
            .get(&EffectKind::None)
            .ok_or("identity pipeline missing")?
            .offscreen;

        self.write_uniforms(queue, effects);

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
        self.encode_stack(&mut encoder, effects);
        {
            // Final identity pass: resample the stack output (or the raw
            // source for an empty stack) into the readback target. Identity
            // ignores its uniform slice, so offset 0 is always safe.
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
            pass.set_pipeline(identity);
            pass.set_bind_group(0, targets.final_bg(effects.len().min(MAX_STACK)), &[0]);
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

    /// Upload a new image and rebuild the source + ping-pong targets around it.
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
        let source_view = texture.create_view(&wgpu::TextureViewDescriptor::default());

        // Ping-pong intermediates at source resolution: rendered into by one
        // pass, sampled by the next.
        let intermediate = |label| {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: SAVE_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            tex.create_view(&wgpu::TextureViewDescriptor::default())
        };
        let ping_view = intermediate("pixrupt.ping");
        let pong_view = intermediate("pixrupt.pong");

        self.targets = Some(StackTargets {
            source_bg: self.make_bind_group(device, &source_view),
            ping_bg: self.make_bind_group(device, &ping_view),
            pong_bg: self.make_bind_group(device, &pong_view),
            ping_view,
            pong_view,
            width: up.width,
            height: up.height,
        });
    }
}

/// Per-frame paint callback: writes the stack's uniforms, optionally
/// (re)uploads the image, encodes the intermediate stack passes, then paints
/// the final output into the egui canvas via the identity pipeline.
pub struct EffectCallback {
    pub effects: Vec<Effect>,
    pub upload: Option<TextureUpload>,
}

impl egui_wgpu::CallbackTrait for EffectCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen: &egui_wgpu::ScreenDescriptor,
        encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let res: &mut RenderResources = resources.get_mut().unwrap();
        if let Some(up) = &self.upload {
            res.upload_texture(device, queue, up);
        }
        res.write_uniforms(queue, &self.effects);
        res.encode_stack(encoder, &self.effects);
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::epaint::PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        let res: &RenderResources = resources.get().unwrap();
        if let (Some(targets), Some(identity)) =
            (&res.targets, res.pipelines.get(&EffectKind::None))
        {
            // Identity ignores its uniform slice; offset 0 is always valid.
            render_pass.set_pipeline(&identity.onscreen);
            render_pass.set_bind_group(
                0,
                targets.final_bg(self.effects.len().min(MAX_STACK)),
                &[0],
            );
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
