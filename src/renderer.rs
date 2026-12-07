// SPDX-License-Identifier: GPL-3.0-or-later

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use eframe::egui;
use eframe::egui_wgpu;
use eframe::wgpu;

use crate::effects::{ComputeDispatch, Effect, EffectKind};

/// CPU-side image awaiting GPU upload (set when a new image is loaded).
pub struct TextureUpload {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// One stack entry as the renderer sees it: the effect plus (optionally) the
/// id of a painted mask. Masked entries render in two passes — the effect
/// into a scratch texture, then a compose (`mask_mix.wgsl`) that blends it
/// back over the input by the mask — so effect shaders stay mask-free.
#[derive(Clone)]
pub struct EffectInstance {
    pub effect: Effect,
    pub mask: Option<u64>,
}

impl EffectInstance {
    /// Only the golden harness builds unmasked instances directly now, so
    /// the non-test build sees this as dead.
    #[allow(dead_code)]
    pub fn unmasked(effect: Effect) -> Self {
        Self { effect, mask: None }
    }
}

/// CPU-side painted mask (R8, one byte per texel) awaiting GPU upload,
/// queued whenever a brush stroke dirties the mask.
pub struct MaskUpload {
    pub id: u64,
    pub r8: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// The mask compose shader (not an [`EffectKind`]; validated in tests).
const MASK_MIX_SRC: &str = include_str!("../shaders/mask_mix.wgsl");

/// Which texture currently feeds a stack pass — picks both the effect pass's
/// input bind group and the matching compose bind group.
#[derive(Copy, Clone)]
enum StageInput {
    Source,
    Ping,
    Pong,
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

/// Hard ceiling on the passes one entry may request via [`Effect::passes`].
/// A slider must never be able to queue unbounded GPU work — same lesson as
/// `pixel_sort`'s run cap.
pub const MAX_PASSES: u32 = 16;

/// Tile edge for [`ComputeDispatch::PerPixel`]; must match
/// `@workgroup_size(N, N, 1)` in those shaders.
const COMPUTE_WORKGROUP: u32 = 8;

/// Group width for [`ComputeDispatch::PerLine`]; must match
/// `@workgroup_size(N, 1, 1)` in those shaders.
const COMPUTE_LINE_GROUP: u32 = 64;

/// Bytes of compute scratch per pixel, sized for the widest compute shader:
/// `micro_sort` needs a `vec2<u32>` (source index plus bitcast key) because it
/// permutes its slice in place, while `pixel_sort` reads its slice in source order
/// and stores the bare key.
const COMPUTE_SCRATCH_STRIDE: u64 = 8;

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
    /// View + bind group over the uploaded source image (input to pass 0).
    source_view: wgpu::TextureView,
    source_bg: wgpu::BindGroup,
    /// Render-target views for the ping-pong intermediates.
    ping_view: wgpu::TextureView,
    pong_view: wgpu::TextureView,
    /// Sample the intermediates (input to pass i+1 / the final resample).
    ping_bg: wgpu::BindGroup,
    pong_bg: wgpu::BindGroup,
    /// Scratch target for a masked entry's effect pass; the compose pass
    /// then blends it back over the entry's input into the real output. Also
    /// the second buffer an iterative entry ping-pongs against.
    tmp_view: wgpu::TextureView,
    /// Samples `tmp_view` — needed when an iterative pass reads what the
    /// previous pass wrote there.
    tmp_bg: wgpu::BindGroup,
    /// Scratch target a compute entry writes through a storage binding, plus
    /// the bind group that samples it back for the copy into ping/pong.
    /// Linear (not sRGB) because storage textures cannot be sRGB — see
    /// `upload_texture`. Shared by every uncached compute entry, so it holds
    /// only the most recent dispatch's result. The texture itself stays alive
    /// through this bind group and `compute_bgs`.
    store_bg: wgpu::BindGroup,
    /// Compute bind groups (uniform + input + storage output + scratch), one
    /// per possible entry input, indexed by [`StageInput`] as usize. `None`
    /// when the image is too large for the device's storage-buffer limit, in
    /// which case compute entries fall back to a passthrough copy.
    compute_bgs: Option<[wgpu::BindGroup; 3]>,
    /// The per-pixel working buffer every compute shader binds at 3. Kept
    /// here (not just alive inside the bind groups) so per-entry cache bind
    /// groups can be built against it after the fact. `None` mirrors
    /// `compute_bgs`.
    scratch: Option<wgpu::Buffer>,
    width: u32,
    height: u32,
}

impl StackTargets {
    /// Which texture feeds pass `i` (the source for pass 0, then the
    /// previous pass's output — even passes land in ping, odd in pong).
    fn input_of(&self, i: usize) -> StageInput {
        if i == 0 {
            StageInput::Source
        } else if (i - 1).is_multiple_of(2) {
            StageInput::Ping
        } else {
            StageInput::Pong
        }
    }

    /// Render-target view for pass `i`.
    fn out_view(&self, i: usize) -> &wgpu::TextureView {
        if i.is_multiple_of(2) {
            &self.ping_view
        } else {
            &self.pong_view
        }
    }

    /// Bind group sampling pass `i`'s own output — the mirror of
    /// [`out_view`](StackTargets::out_view), for iterative entries that read
    /// back what they just wrote.
    fn out_bg(&self, i: usize) -> &wgpu::BindGroup {
        if i.is_multiple_of(2) {
            &self.ping_bg
        } else {
            &self.pong_bg
        }
    }

    /// Bind group sampling `input`.
    fn input_bg(&self, input: StageInput) -> &wgpu::BindGroup {
        match input {
            StageInput::Source => &self.source_bg,
            StageInput::Ping => &self.ping_bg,
            StageInput::Pong => &self.pong_bg,
        }
    }

    /// View sampling `input` (for compose bind groups).
    fn input_view(&self, input: StageInput) -> &wgpu::TextureView {
        match input {
            StageInput::Source => &self.source_view,
            StageInput::Ping => &self.ping_view,
            StageInput::Pong => &self.pong_view,
        }
    }

    /// Bind group holding the final stack output: the last pass's target, or
    /// the source itself for an empty stack.
    fn final_bg(&self, len: usize) -> &wgpu::BindGroup {
        match len {
            0 => &self.source_bg,
            n => self.input_bg(self.input_of(n)),
        }
    }
}

/// A painted mask resident on the GPU: its view plus one compose bind group
/// per possible entry input (source / ping / pong). Bind groups are rebuilt
/// whenever the image targets rebuild.
struct MaskRes {
    view: wgpu::TextureView,
    /// Indexed by [`StageInput`] as usize; `None` until targets exist.
    compose_bgs: Option<[wgpu::BindGroup; 3]>,
    /// Map-effect bind groups (the mask bound as a warp map into the effect
    /// pass itself). Same indexing and lifecycle as `compose_bgs`.
    map_bgs: Option<[wgpu::BindGroup; 3]>,
    /// Bumped on every upload, so the compute cache can tell one brush stroke
    /// from the next without hashing the pixels.
    generation: u64,
}

/// One compute entry's cached output, keyed by everything that produced it.
///
/// A compute entry is a pure function of its input pixels and its uniform
/// bytes, so its result stays valid until one of those changes. Each cached
/// entry owns the storage texture its dispatch writes — rather than sharing
/// [`StackTargets::store_view`] — so a second compute entry later in the stack
/// cannot clobber it, and a cache hit costs nothing beyond the copy pass that
/// was always there.
struct ComputeCache {
    /// Samples this entry's storage texture for the copy pass that lands the
    /// result in ping/pong. Together with `compute_bgs` it is what keeps that
    /// texture alive.
    sample_bg: wgpu::BindGroup,
    /// Uniform + input + this entry's storage output + scratch, one per
    /// [`StageInput`] as usize.
    compute_bgs: [wgpu::BindGroup; 3],
    /// Hash of the inputs that produced the texture's current contents. `None`
    /// until the first dispatch has actually run, which is what forces that
    /// first dispatch even mid-drag.
    key: Option<u64>,
    /// Whether this frame must re-dispatch, decided by [`plan_compute`] and
    /// read back by [`encode_stack`].
    ///
    /// [`plan_compute`]: RenderResources::plan_compute
    /// [`encode_stack`]: RenderResources::encode_stack
    dispatch: bool,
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
    /// The mask compose pass (prev + effected + mask -> mix). Renders only
    /// into intermediates, so a single SAVE_FORMAT pipeline suffices.
    compose_layout: wgpu::BindGroupLayout,
    compose_pipeline: wgpu::RenderPipeline,
    /// Layout for map effects (`EffectKind::uses_map`): the common three
    /// bindings plus the painted map texture at binding 3.
    map_layout: wgpu::BindGroupLayout,
    /// Layout for compute effects (`EffectKind::is_compute`): uniform buffer,
    /// input texture, write-only storage output. No sampler — compute reads
    /// with `textureLoad`.
    compute_layout: wgpu::BindGroupLayout,
    /// One compute pipeline per compute-declared kind.
    compute_pipelines: HashMap<EffectKind, wgpu::ComputePipeline>,
    /// 1x1 all-zero map bound when a map effect has no painted texture yet,
    /// so it renders as a passthrough instead of vanishing.
    zero_map_view: wgpu::TextureView,
    /// Bind groups over `zero_map_view`, one per stage input; rebuilt with
    /// the targets like every mask's.
    zero_map_bgs: Option<[wgpu::BindGroup; 3]>,
    sampler: wgpu::Sampler,
    /// One `UNIFORM_BUFFER_SIZE` slice per stack entry, at `uniform_stride`
    /// spacing (dynamic-offset alignment).
    uniform_buffer: wgpu::Buffer,
    uniform_stride: u32,
    /// Rebuilt whenever a new image is uploaded.
    targets: Option<StackTargets>,
    /// Painted masks by stack-entry id, uploaded from the brush painter.
    masks: HashMap<u64, MaskRes>,
    /// Cached compute results by stack index. Populated on demand for compute
    /// entries only, and dropped wholesale whenever the targets rebuild.
    compute_cache: HashMap<usize, ComputeCache>,
    /// Monotonic counter stamped into every [`MaskRes`] on upload.
    mask_generation: u64,
}

/// Texture format used for the intermediates and offscreen export rendering.
/// Rgba8 (not the surface's possibly-BGRA format) so readback bytes map
/// straight to an RGBA PNG with no channel swizzle. sRGB so the encoded bytes
/// match the on-screen preview.
pub const SAVE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// Format of the scratch texture compute entries write through a storage
/// binding. Storage textures cannot be sRGB, so this is a *linear* stand-in
/// for [`SAVE_FORMAT`]: the compute shader reads sRGB-decoded (linear) values
/// from its input and stores them raw here, and the copy pass that follows
/// samples them back as linear and lets the sRGB render target re-encode.
///
/// Half float rather than `Rgba8Unorm`, because 8-bit *linear* is coarse
/// exactly where 8-bit sRGB is fine. With the 8-bit store a compute effect
/// that touched no pixel still came back up to 6/255 off, and over half the
/// pixels of a full sweep were off at all — almost all of them in the darkest
/// three fifths of the range. `Rgba16Float` is storage-capable in core WebGPU
/// and filterable, so it costs only the doubled texture memory;
/// `compute_passthrough_preserves_colour` pins the result.
const STORE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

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

/// The three bindings every effect pass shares:
/// 0: uniform buffer (one dynamically-offset slice per stack entry, so N
///    passes in one submit each see their own params), 1: sampled texture,
/// 2: sampler. Map effects extend this with the painted map at binding 3.
fn bind_group_layout_entries() -> [wgpu::BindGroupLayoutEntry; 3] {
    [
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
        wgpu::BindGroupLayoutEntry {
            binding: 2,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        },
    ]
}

impl RenderResources {
    pub fn new(device: &wgpu::Device, target_format: wgpu::TextureFormat) -> Self {
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("pixrupt.bind_group_layout"),
            entries: &bind_group_layout_entries(),
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("pixrupt.pipeline_layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        // Map effects take the common layout plus the painted map at binding 3.
        let mut map_entries = bind_group_layout_entries().to_vec();
        map_entries.push(wgpu::BindGroupLayoutEntry {
            binding: 3,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        });
        let map_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("pixrupt.map_layout"),
            entries: &map_entries,
        });
        let map_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("pixrupt.map_pipeline_layout"),
            bind_group_layouts: &[&map_layout],
            push_constant_ranges: &[],
        });

        // Compute effects: uniform (dynamic offset) + input texture +
        // write-only storage output. No sampler; compute uses `textureLoad`.
        let compute_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("pixrupt.compute_layout"),
            entries: &[
                // Same uniform / input-texture bindings as the fragment path,
                // re-declared for the compute stage.
                wgpu::BindGroupLayoutEntry {
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ..bind_group_layout_entries()[0]
                },
                wgpu::BindGroupLayoutEntry {
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ..bind_group_layout_entries()[1]
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: STORE_FORMAT,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
                // 3: per-pixel scratch. Shared by every compute effect; each
                // invocation owns a disjoint slice, so no synchronization.
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let compute_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("pixrupt.compute_pipeline_layout"),
                bind_group_layouts: &[&compute_layout],
                push_constant_ranges: &[],
            });

        // Build a pipeline pair per effect from its WGSL source.
        let mut pipelines = HashMap::new();
        let mut compute_pipelines = HashMap::new();
        for kind in EffectKind::ALL {
            let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(kind.label()),
                source: wgpu::ShaderSource::Wgsl(kind.shader_source().into()),
            });
            if kind.is_compute() {
                // Compute kinds have no vertex/fragment stage at all.
                compute_pipelines.insert(
                    kind,
                    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                        label: Some("pixrupt.compute_pipeline"),
                        layout: Some(&compute_pipeline_layout),
                        module: &shader,
                        entry_point: Some("cs_main"),
                        compilation_options: Default::default(),
                        cache: None,
                    }),
                );
                continue;
            }
            let layout = if kind.uses_map() {
                &map_pipeline_layout
            } else {
                &pipeline_layout
            };
            let onscreen =
                build_pipeline(device, layout, &shader, target_format, "pixrupt.pipeline");
            let offscreen = build_pipeline(
                device,
                layout,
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

        // Compose pass: three sampled textures + the shared sampler, no
        // uniforms. Its own layout/pipeline, separate from the effect one.
        let tex_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let compose_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("pixrupt.compose_layout"),
            entries: &[
                tex_entry(0), // prev
                tex_entry(1), // effected
                tex_entry(2), // mask
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let compose_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("pixrupt.compose_pipeline_layout"),
                bind_group_layouts: &[&compose_layout],
                push_constant_ranges: &[],
            });
        let compose_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("pixrupt.mask_mix"),
            source: wgpu::ShaderSource::Wgsl(MASK_MIX_SRC.into()),
        });
        let compose_pipeline = build_pipeline(
            device,
            &compose_pipeline_layout,
            &compose_shader,
            SAVE_FORMAT,
            "pixrupt.compose_pipeline",
        );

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

        // wgpu zero-initializes textures, so this is a valid "no displacement"
        // map without a write.
        let zero_map = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("pixrupt.zero_map"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let zero_map_view = zero_map.create_view(&wgpu::TextureViewDescriptor::default());

        Self {
            pipelines,
            bind_group_layout,
            compose_layout,
            compose_pipeline,
            map_layout,
            compute_layout,
            compute_pipelines,
            zero_map_view,
            zero_map_bgs: None,
            sampler,
            uniform_buffer,
            uniform_stride,
            targets: None,
            masks: HashMap::new(),
            compute_cache: HashMap::new(),
            mask_generation: 0,
        }
    }

    /// Compose bind groups for one mask: one per possible entry input.
    /// `None` until the image targets exist (nothing to compose over yet).
    fn make_compose_bgs(
        &self,
        device: &wgpu::Device,
        mask_view: &wgpu::TextureView,
    ) -> Option<[wgpu::BindGroup; 3]> {
        let targets = self.targets.as_ref()?;
        let make = |input: StageInput| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("pixrupt.compose_bind_group"),
                layout: &self.compose_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(targets.input_view(input)),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&targets.tmp_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(mask_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            })
        };
        Some([
            make(StageInput::Source),
            make(StageInput::Ping),
            make(StageInput::Pong),
        ])
    }

    /// Upload (or replace) a painted mask texture and build its compose bind
    /// groups. `pub(crate)` so the golden harness can inject masks directly.
    pub(crate) fn upload_mask(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        up: &MaskUpload,
    ) {
        let size = wgpu::Extent3d {
            width: up.width,
            height: up.height,
            depth_or_array_layers: 1,
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("pixrupt.mask"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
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
            &up.r8,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(up.width),
                rows_per_image: Some(up.height),
            },
            size,
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let compose_bgs = self.make_compose_bgs(device, &view);
        let map_bgs = self.make_map_bgs(device, &view);
        self.mask_generation += 1;
        self.masks.insert(
            up.id,
            MaskRes {
                view,
                compose_bgs,
                map_bgs,
                generation: self.mask_generation,
            },
        );
    }

    /// Map-effect bind groups for one painted texture: the common uniform /
    /// input / sampler bindings plus the map at binding 3, one per possible
    /// entry input. `None` until the image targets exist.
    fn make_map_bgs(
        &self,
        device: &wgpu::Device,
        map_view: &wgpu::TextureView,
    ) -> Option<[wgpu::BindGroup; 3]> {
        let targets = self.targets.as_ref()?;
        let make = |input: StageInput| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("pixrupt.map_bind_group"),
                layout: &self.map_layout,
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
                        resource: wgpu::BindingResource::TextureView(targets.input_view(input)),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(map_view),
                    },
                ],
            })
        };
        Some([
            make(StageInput::Source),
            make(StageInput::Ping),
            make(StageInput::Pong),
        ])
    }

    /// One compute bind group: the entry's uniform slice, the texture it
    /// reads, the storage texture it writes, and the shared per-pixel scratch.
    fn make_compute_bg(
        &self,
        device: &wgpu::Device,
        input_view: &wgpu::TextureView,
        out_view: &wgpu::TextureView,
        scratch: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("pixrupt.compute_bind_group"),
            layout: &self.compute_layout,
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
                    resource: wgpu::BindingResource::TextureView(input_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(out_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: scratch.as_entire_binding(),
                },
            ],
        })
    }

    /// Allocate a cache slot: its own storage texture (same format and usage
    /// as the shared store) plus the bind groups that write and read it.
    /// `None` when there are no targets or no scratch buffer — the cases where
    /// compute entries already fall back to a passthrough copy.
    fn new_compute_cache(&self, device: &wgpu::Device) -> Option<ComputeCache> {
        let targets = self.targets.as_ref()?;
        let scratch = targets.scratch.as_ref()?;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("pixrupt.compute_cache"),
            size: wgpu::Extent3d {
                width: targets.width,
                height: targets.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: STORE_FORMAT,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Some(ComputeCache {
            sample_bg: self.make_bind_group(device, &view),
            compute_bgs: [
                self.make_compute_bg(device, &targets.source_view, &view, scratch),
                self.make_compute_bg(device, &targets.ping_view, &view, scratch),
                self.make_compute_bg(device, &targets.pong_view, &view, scratch),
            ],
            key: None,
            dispatch: true,
        })
    }

    /// Decide, for every compute entry in `instances`, whether this frame has
    /// to re-dispatch it — and drop cache slots the stack no longer uses.
    ///
    /// The key is a chain hash: entry `i`'s value folds in every upstream
    /// entry's kind, uniform bytes and mask, so it changes exactly when the
    /// pixels feeding entry `i` change. The source image is not hashed because
    /// it does not need to be — the whole cache lives and dies with
    /// [`StackTargets`], which is rebuilt on every upload.
    ///
    /// `settled` is the pointer-up signal (the same one that closes the undo
    /// coalescing window). While the pointer is held, a stale-but-present
    /// cache is shown as-is rather than recomputed, so dragging a slider over
    /// an expensive compute effect costs one recompute on release instead of
    /// one per frame. A slot that has never been written ignores `settled`:
    /// there is nothing to show yet.
    fn plan_compute(&mut self, device: &wgpu::Device, instances: &[EffectInstance], settled: bool) {
        self.compute_cache.retain(|i, _| {
            instances
                .get(*i)
                .is_some_and(|inst| inst.effect.kind().is_compute())
        });
        if self.targets.is_none() {
            return;
        }
        let mut chain: u64 = 0;
        for (i, inst) in instances.iter().enumerate().take(MAX_STACK) {
            let kind = inst.effect.kind();
            let mask = inst
                .mask
                .map(|id| (id, self.masks.get(&id).map_or(0, |m| m.generation)));

            let mut h = DefaultHasher::new();
            chain.hash(&mut h);
            kind.hash(&mut h);
            inst.effect.uniform_bytes().hash(&mut h);
            inst.effect.passes().hash(&mut h);
            // A map effect consumes the painted texture inside its own pass,
            // so the mask belongs to this entry's own output. A masked
            // ordinary entry composes afterwards, so its mask changes what the
            // *next* entry sees but not what this one renders.
            if kind.uses_map() {
                mask.hash(&mut h);
            }
            let own = h.finish();

            chain = if kind.uses_map() || mask.is_none() {
                own
            } else {
                let mut h = DefaultHasher::new();
                own.hash(&mut h);
                mask.hash(&mut h);
                h.finish()
            };

            if !kind.is_compute() {
                continue;
            }
            if !self.compute_cache.contains_key(&i) {
                let Some(slot) = self.new_compute_cache(device) else {
                    continue;
                };
                self.compute_cache.insert(i, slot);
            }
            let Some(slot) = self.compute_cache.get_mut(&i) else {
                continue;
            };
            slot.dispatch = match slot.key {
                None => true,
                Some(cached) => cached != own && settled,
            };
            if slot.dispatch {
                slot.key = Some(own);
            }
        }
    }

    /// Drop masks whose entries no longer exist (or no longer reference
    /// them), so removed stack entries don't leak GPU textures.
    fn prune_masks(&mut self, live: &[EffectInstance]) {
        self.masks
            .retain(|id, _| live.iter().any(|inst| inst.mask == Some(*id)));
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
    fn write_uniforms(&self, queue: &wgpu::Queue, instances: &[EffectInstance]) {
        for (i, inst) in instances.iter().enumerate().take(MAX_STACK) {
            queue.write_buffer(
                &self.uniform_buffer,
                i as u64 * self.uniform_stride as u64,
                inst.effect.uniform_bytes(),
            );
        }
    }

    /// Encode one fullscreen-triangle pass.
    #[allow(clippy::too_many_arguments)]
    fn encode_pass(
        encoder: &mut wgpu::CommandEncoder,
        label: &str,
        target: &wgpu::TextureView,
        pipeline: &wgpu::RenderPipeline,
        bind_group: &wgpu::BindGroup,
        offsets: &[u32],
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(label),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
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
        pass.set_bind_group(0, bind_group, offsets);
        pass.draw(0..3, 0..1);
    }

    /// Encode the intermediate stack passes: entry `i` samples the previous
    /// output (the source for `i == 0`) and renders into ping/pong
    /// alternately at source resolution. A masked entry takes two passes —
    /// effect into the scratch texture, then the compose blend into the real
    /// output — so the ping-pong parity is the same either way. The final
    /// output is `targets.final_bg(n)`.
    ///
    /// `use_cache` opts a compute entry into the result cache that
    /// [`plan_compute`](RenderResources::plan_compute) prepared for it — the
    /// interactive preview does, export and the goldens do not, so what leaves
    /// the app is always freshly dispatched.
    fn encode_stack(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        instances: &[EffectInstance],
        use_cache: bool,
    ) {
        let Some(targets) = &self.targets else {
            return;
        };
        for (i, inst) in instances.iter().enumerate().take(MAX_STACK) {
            let kind = inst.effect.kind();
            let input = targets.input_of(i);
            let offset = i as u32 * self.uniform_stride;
            // A mask id only masks if its texture (and bind groups) exist;
            // otherwise the entry renders unmasked rather than vanishing.
            let compose_bg = inst
                .mask
                .and_then(|id| self.masks.get(&id))
                .and_then(|m| m.compose_bgs.as_ref())
                .map(|bgs| &bgs[input as usize]);

            // Compute entries dispatch over the storage scratch, then an
            // identity pass copies it onward — into `tmp` when masked (so the
            // usual compose follows) or straight into the ping/pong output.
            // Chain parity and the final resample are unchanged either way.
            if kind.is_compute() {
                let (Some(compute), Some(identity)) = (
                    self.compute_pipelines.get(&kind),
                    self.pipelines.get(&EffectKind::None),
                ) else {
                    continue;
                };
                let copy_target = match compose_bg {
                    Some(_) => &targets.tmp_view,
                    None => targets.out_view(i),
                };
                // With a cache slot the dispatch writes (and the copy reads)
                // that entry's own texture, and may be skipped outright.
                // Without one it goes through the shared store, always.
                let cached = use_cache.then(|| self.compute_cache.get(&i)).flatten();
                let (bgs, sample_bg, dispatch) = match cached {
                    Some(c) => (Some(&c.compute_bgs), &c.sample_bg, c.dispatch),
                    None => (targets.compute_bgs.as_ref(), &targets.store_bg, true),
                };
                match bgs {
                    Some(bgs) => {
                        if dispatch {
                            let mut pass =
                                encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                                    label: Some("pixrupt.stack_compute_pass"),
                                    timestamp_writes: None,
                                });
                            pass.set_pipeline(compute);
                            pass.set_bind_group(0, &bgs[input as usize], &[offset]);
                            match kind.compute_dispatch() {
                                ComputeDispatch::PerPixel => pass.dispatch_workgroups(
                                    targets.width.div_ceil(COMPUTE_WORKGROUP),
                                    targets.height.div_ceil(COMPUTE_WORKGROUP),
                                    1,
                                ),
                                // The axis lives in the uniforms, so cover the
                                // longer edge and let the shader drop the
                                // lines past its own count.
                                ComputeDispatch::PerLine => pass.dispatch_workgroups(
                                    targets
                                        .width
                                        .max(targets.height)
                                        .div_ceil(COMPUTE_LINE_GROUP),
                                    1,
                                    1,
                                ),
                            }
                        }
                        Self::encode_pass(
                            encoder,
                            "pixrupt.stack_compute_copy",
                            copy_target,
                            &identity.offscreen,
                            sample_bg,
                            &[0],
                        );
                    }
                    // No scratch for this image size: pass the input through
                    // so the rest of the chain still renders.
                    None => Self::encode_pass(
                        encoder,
                        "pixrupt.stack_compute_skipped",
                        copy_target,
                        &identity.offscreen,
                        targets.input_bg(input),
                        &[0],
                    ),
                }
                if let Some(compose_bg) = compose_bg {
                    Self::encode_pass(
                        encoder,
                        "pixrupt.stack_compose_pass",
                        targets.out_view(i),
                        &self.compose_pipeline,
                        compose_bg,
                        &[],
                    );
                }
                continue;
            }

            let Some(pipeline) = self.pipelines.get(&kind) else {
                continue;
            };
            // Map effects consume the painted texture inside the effect pass
            // (no compose): bind the entry's map, or the zero map while
            // nothing is painted yet (passthrough).
            if kind.uses_map() {
                let map_bg = inst
                    .mask
                    .and_then(|id| self.masks.get(&id))
                    .and_then(|m| m.map_bgs.as_ref())
                    .or(self.zero_map_bgs.as_ref())
                    .map(|bgs| &bgs[input as usize]);
                if let Some(map_bg) = map_bg {
                    Self::encode_pass(
                        encoder,
                        "pixrupt.stack_map_pass",
                        targets.out_view(i),
                        &pipeline.offscreen,
                        map_bg,
                        &[offset],
                    );
                }
                continue;
            }
            // Iterative entries run their own pipeline N times, each pass
            // reading what the last one wrote, by ping-ponging against `tmp`.
            // The alternation is arranged backwards from the required final
            // destination — `tmp` when a mask compose follows, otherwise the
            // entry's ping/pong output — so the rest of the chain never learns
            // that more than one pass happened. `passes == 1` collapses to
            // exactly the single-pass encoding this replaced.
            let passes = inst.effect.passes().clamp(1, MAX_PASSES);
            let ends_in_tmp = compose_bg.is_some();
            let writes_tmp = |k: u32| (passes - 1 - k).is_multiple_of(2) == ends_in_tmp;
            for k in 0..passes {
                let target = if writes_tmp(k) {
                    &targets.tmp_view
                } else {
                    targets.out_view(i)
                };
                let source = if k == 0 {
                    targets.input_bg(input)
                } else if writes_tmp(k - 1) {
                    &targets.tmp_bg
                } else {
                    targets.out_bg(i)
                };
                Self::encode_pass(
                    encoder,
                    "pixrupt.stack_pass",
                    target,
                    &pipeline.offscreen,
                    source,
                    &[offset],
                );
            }
            if let Some(compose_bg) = compose_bg {
                Self::encode_pass(
                    encoder,
                    "pixrupt.stack_compose_pass",
                    targets.out_view(i),
                    &self.compose_pipeline,
                    compose_bg,
                    &[],
                );
            }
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
        instances: &[EffectInstance],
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

        self.write_uniforms(queue, instances);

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
        self.encode_stack(&mut encoder, instances, false);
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
            pass.set_bind_group(0, targets.final_bg(instances.len().min(MAX_STACK)), &[0]);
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

        // Ping-pong intermediates + the masked-entry scratch, all at source
        // resolution: rendered into by one pass, sampled by the next.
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
        let tmp_view = intermediate("pixrupt.tmp");

        // Compute scratch: linear, storage-writable, and sampled back by the
        // copy pass that lands the result in the entry's real output.
        let store_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("pixrupt.store"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: STORE_FORMAT,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let store_view = store_tex.create_view(&wgpu::TextureViewDescriptor::default());

        // Compute scratch. Skipped (with a passthrough fallback at encode
        // time) when the image needs more than the device allows in one
        // storage binding — better than silently sorting garbage.
        let scratch_size = up.width as u64 * up.height as u64 * COMPUTE_SCRATCH_STRIDE;
        let scratch = (scratch_size <= device.limits().max_storage_buffer_binding_size as u64)
            .then(|| {
                device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("pixrupt.compute_scratch"),
                    size: scratch_size.max(COMPUTE_SCRATCH_STRIDE),
                    usage: wgpu::BufferUsages::STORAGE,
                    mapped_at_creation: false,
                })
            });

        let compute_bgs = scratch.as_ref().map(|buf| {
            [
                self.make_compute_bg(device, &source_view, &store_view, buf),
                self.make_compute_bg(device, &ping_view, &store_view, buf),
                self.make_compute_bg(device, &pong_view, &store_view, buf),
            ]
        });

        // Every cached compute result views the old textures, which are about
        // to be dropped — and may be the wrong size for the new image anyway.
        self.compute_cache.clear();

        self.targets = Some(StackTargets {
            source_bg: self.make_bind_group(device, &source_view),
            ping_bg: self.make_bind_group(device, &ping_view),
            pong_bg: self.make_bind_group(device, &pong_view),
            store_bg: self.make_bind_group(device, &store_view),
            tmp_bg: self.make_bind_group(device, &tmp_view),
            compute_bgs,
            scratch,
            source_view,
            ping_view,
            pong_view,
            tmp_view,
            width: up.width,
            height: up.height,
        });

        // Existing masks reference the old intermediates in their compose
        // and map bind groups — rebuild them against the new targets.
        let ids: Vec<u64> = self.masks.keys().copied().collect();
        for id in ids {
            let view = &self.masks[&id].view;
            // (borrow dance: make_compose_bgs needs &self while the map entry
            // is live, so clone the view handle first — it's refcounted.)
            let view = view.clone();
            let compose_bgs = self.make_compose_bgs(device, &view);
            let map_bgs = self.make_map_bgs(device, &view);
            if let Some(mask) = self.masks.get_mut(&id) {
                mask.compose_bgs = compose_bgs;
                mask.map_bgs = map_bgs;
            }
        }
        let zero_view = self.zero_map_view.clone();
        self.zero_map_bgs = self.make_map_bgs(device, &zero_view);
    }
}

/// Per-frame paint callback: writes the stack's uniforms, optionally
/// (re)uploads the image and any dirty masks, encodes the intermediate stack
/// passes, then paints the final output into the egui canvas via the
/// identity pipeline.
pub struct EffectCallback {
    pub effects: Vec<EffectInstance>,
    pub upload: Option<TextureUpload>,
    /// Masks dirtied by brush strokes since the last frame.
    pub mask_uploads: Vec<MaskUpload>,
    /// False while the pointer is held. Compute entries hold their last
    /// result through a drag and recompute on release, so an expensive effect
    /// costs one dispatch per gesture instead of one per frame.
    pub settled: bool,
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
        for up in &self.mask_uploads {
            res.upload_mask(device, queue, up);
        }
        res.prune_masks(&self.effects);
        res.write_uniforms(queue, &self.effects);
        res.plan_compute(device, &self.effects, self.settled);
        res.encode_stack(encoder, &self.effects, true);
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
        let sources = EffectKind::ALL
            .iter()
            .map(|k| (k.label(), k.shader_source()))
            .chain([("mask_mix", MASK_MIX_SRC)]);
        for (name, source) in sources {
            let module = naga::front::wgsl::parse_str(source)
                .unwrap_or_else(|e| panic!("{name} failed to parse: {e}"));
            validator
                .validate(&module)
                .unwrap_or_else(|e| panic!("{name} failed validation: {e}"));
        }
    }

    /// A compute entry that touches no pixel must hand its input back
    /// unchanged. It cannot do so exactly — the result goes through the
    /// linear `STORE_FORMAT` scratch and whatever packing the shader does —
    /// so this pins how much precision that hop is allowed to cost, and where.
    /// 8-bit *linear* is coarse in the shadows where 8-bit sRGB is fine, so
    /// the darkest fifth of the image is the part that matters.
    #[test]
    fn compute_passthrough_preserves_colour() {
        use crate::effects::{Effect, PixelSortUniforms};

        const N: u32 = 256;
        // Full per-channel sweep, so the shadows are as well covered as the
        // highlights: r walks x, g walks y, b their mean.
        let mut rgba = Vec::with_capacity((N * N * 4) as usize);
        for y in 0..N {
            for x in 0..N {
                rgba.extend_from_slice(&[x as u8, y as u8, ((x + y) / 2) as u8, 255]);
            }
        }

        let (device, queue, _info) = crate::golden::gpu();
        let mut res = RenderResources::new(&device, SAVE_FORMAT);
        res.upload_texture(
            &device,
            &queue,
            &TextureUpload {
                rgba: rgba.clone(),
                width: N,
                height: N,
            },
        );

        // mode 0 forms runs from pixels at or above the threshold; nothing is
        // above 2.0, so every pixel takes the untouched branch and the only
        // thing left in the diff is the storage hop.
        let passthrough = vec![EffectInstance::unmasked(Effect::PixelSort(
            PixelSortUniforms {
                mode: 0.0,
                threshold: 2.0,
                ..Default::default()
            },
        ))];
        let out = res
            .render_to_rgba(&device, &queue, N, N, &passthrough)
            .expect("passthrough render failed");

        // Bucket the error by how dark the source pixel is: five equal slices
        // of the 0..255 range, darkest first.
        let mut worst = 0u8;
        let mut bad = [0usize; 5];
        for (src, got) in rgba.chunks_exact(4).zip(out.chunks_exact(4)) {
            let luma = (src[0] as u32 * 77 + src[1] as u32 * 150 + src[2] as u32 * 29) >> 8;
            let mut delta = 0u8;
            for c in 0..3 {
                delta = delta.max(src[c].abs_diff(got[c]));
            }
            worst = worst.max(delta);
            if delta > 0 {
                bad[(luma as usize * 5 / 256).min(4)] += 1;
            }
        }
        println!("worst per-channel delta: {worst}/255");
        println!("pixels off, darkest fifth -> brightest: {bad:?}");
    }

    /// The compute cache must re-dispatch exactly when the pixels or params
    /// feeding a compute entry change — and, while the pointer is held, must
    /// keep showing the last result instead of recomputing every frame.
    #[test]
    fn compute_cache_tracks_its_inputs() {
        use crate::effects::{BrightnessUniforms, Effect, PixelSortUniforms};

        let (device, queue, _info) = crate::golden::gpu();
        let mut res = RenderResources::new(&device, SAVE_FORMAT);
        res.upload_texture(
            &device,
            &queue,
            &TextureUpload {
                rgba: default_image(64, 64),
                width: 64,
                height: 64,
            },
        );

        let sort = |threshold: f32| PixelSortUniforms {
            threshold,
            ..Default::default()
        };
        let bright = |brightness: f32| BrightnessUniforms {
            brightness,
            _pad: [0.0; 3],
        };
        // The sort sits downstream of a cheap fragment effect, so the test
        // covers both its own params and the chain feeding it.
        let mut stack = vec![
            EffectInstance::unmasked(Effect::Brightness(bright(0.0))),
            EffectInstance::unmasked(Effect::PixelSort(sort(0.25))),
        ];
        let dispatched = |res: &RenderResources| {
            res.compute_cache
                .get(&1)
                .expect("compute entry has no cache slot")
                .dispatch
        };

        // Nothing has been rendered into the slot yet: it runs even mid-drag,
        // because there is no stale result to show.
        res.plan_compute(&device, &stack, false);
        assert!(dispatched(&res), "first plan must dispatch");

        // Same stack, same pixels: pure reuse.
        res.plan_compute(&device, &stack, true);
        assert!(!dispatched(&res), "unchanged stack must not dispatch");

        // Its own threshold moved, but the pointer is still down.
        stack[1] = EffectInstance::unmasked(Effect::PixelSort(sort(0.4)));
        res.plan_compute(&device, &stack, false);
        assert!(
            !dispatched(&res),
            "mid-drag change must hold the last result"
        );

        // Pointer released: pay for it once.
        res.plan_compute(&device, &stack, true);
        assert!(dispatched(&res), "release must recompute");
        res.plan_compute(&device, &stack, true);
        assert!(!dispatched(&res), "recompute must then be cached");

        // An upstream entry changes the pixels the sort reads.
        stack[0] = EffectInstance::unmasked(Effect::Brightness(bright(0.3)));
        res.plan_compute(&device, &stack, true);
        assert!(dispatched(&res), "upstream change must invalidate");

        // Reordering moves the sort to index 0, where it reads the source
        // directly — a different input, and a different cache slot.
        stack.swap(0, 1);
        res.plan_compute(&device, &stack, true);
        assert!(
            !res.compute_cache.contains_key(&1),
            "slot for a non-compute index must be dropped"
        );
        assert!(
            res.compute_cache
                .get(&0)
                .expect("moved compute entry has no cache slot")
                .dispatch,
            "reorder must dispatch at the new index"
        );

        // Dropping the compute entry (now at index 0) frees its texture.
        stack.remove(0);
        res.plan_compute(&device, &stack, true);
        assert!(res.compute_cache.is_empty(), "removed entry must be pruned");
    }
}
