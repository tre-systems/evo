use crate::simulation::{
    FLOATS_PER_BODY, FLOATS_PER_BOND, FLOATS_PER_CELL, FLOATS_PER_EFFECT, FLOATS_PER_NUTRIENT,
    FLOATS_PER_ROCK,
};
use crate::web::postprocess::{PostProcess, HDR_FORMAT};
use bytemuck::{Pod, Zeroable};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use wasm_bindgen::prelude::*;
use web_sys::HtmlCanvasElement;
use wgpu::util::DeviceExt;

/// Cell instance layout (28 floats / 112 bytes).
/// `color` is already linear RGB.
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct CellInstance {
    prev_pos: [f32; 2],   // offset 0  -> @location(0)
    curr_pos: [f32; 2],   // offset 8  -> @location(1)
    radius: f32,          // offset 16 -> @location(2)
    color: [f32; 3],      // offset 20 -> @location(3) linear RGB
    cell_type: f32,       // offset 32 -> @location(4)
    world_angle: f32,     // offset 36 -> @location(5)
    health: f32,          // offset 40 -> @location(6)
    neural_activity: f32, // offset 44 -> @location(7)
    phase_drive: f32,     // offset 48 -> @location(8)
    birth_progress: f32,  // offset 52 -> @location(9)
    highlight: f32,       // offset 56 -> @location(10)
    ancestor_flag: f32,   // offset 60 -> @location(11)
    extra: [f32; 4],      // offset 64 -> @location(12) (age_frac, org_seed, squash, damage/debris)
    traits: [f32; 4], // offset 80 -> @location(13) (toxin, camouflage, toxin_resist, voice_glow)
    ecology: [f32; 4], // offset 96 -> @location(14) (infection, mating_display, territory, symbiosis)
}

/// Bond instance layout (12 floats / 48 bytes, matching Track A shared ABI).
/// `color_meta.rgb` is already linear RGB; `color_meta.w` carries width + highlight tag.
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct BondInstance {
    prev_endpoints: [f32; 4], // offset 0  -> @location(0) (prev_x0, prev_y0, prev_x1, prev_y1)
    curr_endpoints: [f32; 4], // offset 16 -> @location(1) (x0, y0, x1, y1)
    color_meta: [f32; 4],     // offset 32 -> @location(2) (r, g, b, width_highlight)
}

/// One organism membrane. Cell indices address the cell buffer, bound as read-only storage.
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct BodyInstance {
    range: [f32; 4], // first_cell, cell_count, org_seed, voice_glow
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct RockInstance {
    data: [f32; 4], // x, y, radius, seed
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct NutrientInstance {
    data: [f32; 4], // x, y, radius, kind_energy
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct EffectInstance {
    pos_aux: [f32; 4],
    meta: [f32; 4],
}

const _: () = {
    assert!(std::mem::size_of::<CellInstance>() == FLOATS_PER_CELL * 4);
    assert!(std::mem::size_of::<CellInstance>() == 112);
    assert!(std::mem::offset_of!(CellInstance, prev_pos) == 0);
    assert!(std::mem::offset_of!(CellInstance, curr_pos) == 8);
    assert!(std::mem::offset_of!(CellInstance, radius) == 16);
    assert!(std::mem::offset_of!(CellInstance, color) == 20);
    assert!(std::mem::offset_of!(CellInstance, cell_type) == 32);
    assert!(std::mem::offset_of!(CellInstance, world_angle) == 36);
    assert!(std::mem::offset_of!(CellInstance, health) == 40);
    assert!(std::mem::offset_of!(CellInstance, neural_activity) == 44);
    assert!(std::mem::offset_of!(CellInstance, phase_drive) == 48);
    assert!(std::mem::offset_of!(CellInstance, birth_progress) == 52);
    assert!(std::mem::offset_of!(CellInstance, highlight) == 56);
    assert!(std::mem::offset_of!(CellInstance, ancestor_flag) == 60);
    assert!(std::mem::offset_of!(CellInstance, extra) == 64);
    assert!(std::mem::offset_of!(CellInstance, traits) == 80);
    assert!(std::mem::offset_of!(CellInstance, ecology) == 96);

    assert!(std::mem::size_of::<BondInstance>() == FLOATS_PER_BOND * 4);
    assert!(std::mem::size_of::<BondInstance>() == 48);
    assert!(std::mem::offset_of!(BondInstance, prev_endpoints) == 0);
    assert!(std::mem::offset_of!(BondInstance, curr_endpoints) == 16);
    assert!(std::mem::offset_of!(BondInstance, color_meta) == 32);

    assert!(std::mem::size_of::<BodyInstance>() == FLOATS_PER_BODY * 4);
    assert!(std::mem::size_of::<RockInstance>() == FLOATS_PER_ROCK * 4);
    assert!(std::mem::size_of::<NutrientInstance>() == FLOATS_PER_NUTRIENT * 4);
    assert!(std::mem::size_of::<EffectInstance>() == FLOATS_PER_EFFECT * 4);
};

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct SimulationUniforms {
    world_size: f32,           // offset 0
    interpolation_factor: f32, // offset 4
    camera_zoom: f32,          // offset 8
    camera_x: f32,             // offset 12
    camera_y: f32,             // offset 16
    creature_scale: f32,       // offset 20
    color_mode: f32,           // offset 24
    aspect: f32,               // offset 28
    time: f32,                 // offset 32
    habitat_mode: f32,         // offset 36
    shock_dim: f32,            // offset 40
    shock_mutagen: f32,        // offset 44
    vents: [[f32; 4]; 4],      // offset 48..112: (world_x, world_y, strength, phase)
    prev_color_mode: f32,      // offset 112
    color_blend: f32, // offset 116 (0..1 smooth crossfade from prev_color_mode -> color_mode)
    focus_fade: f32,  // offset 120 (0..1 smooth reticle & clade dimming fade-in)
    px_world: f32,    // offset 124 (world units per screen pixel)
    night: f32,       // offset 128 (0 = noon .. 1 = midnight)
    _pad: [f32; 3],
}

const _: () = {
    assert!(std::mem::size_of::<SimulationUniforms>() == 144);
    assert!(std::mem::align_of::<SimulationUniforms>() <= 16);
    assert!(std::mem::offset_of!(SimulationUniforms, vents) == 48);
    assert!(std::mem::offset_of!(SimulationUniforms, prev_color_mode) == 112);
    assert!(std::mem::offset_of!(SimulationUniforms, color_blend) == 116);
    assert!(std::mem::offset_of!(SimulationUniforms, focus_fade) == 120);
    assert!(std::mem::offset_of!(SimulationUniforms, px_world) == 124);
    assert!(std::mem::offset_of!(SimulationUniforms, night) == 128);
};

/// Per-organism membrane passes. `None` on adapters without storage buffers, where
/// creatures still render as organs joined by nerve cords.
struct BodyRenderer {
    membrane_pipeline: wgpu::RenderPipeline,
    gloss_pipeline: wgpu::RenderPipeline,
    cells_layout: wgpu::BindGroupLayout,
    cells_bind_group: wgpu::BindGroup,
    buffer: wgpu::Buffer,
    capacity: u32,
}

#[wasm_bindgen]
pub struct WebGpuRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    device_lost: Arc<AtomicBool>,
    backdrop_pipeline: wgpu::RenderPipeline,
    rock_pipeline: wgpu::RenderPipeline,
    mote_pipeline: wgpu::RenderPipeline,
    nutrient_pipeline: wgpu::RenderPipeline,
    wake_pipeline: wgpu::RenderPipeline,
    bond_pipeline: wgpu::RenderPipeline,
    cell_pipeline: wgpu::RenderPipeline,
    effect_pipeline: wgpu::RenderPipeline,
    bodies: Option<BodyRenderer>,
    cell_buffer: wgpu::Buffer,
    bond_buffer: wgpu::Buffer,
    rock_buffer: wgpu::Buffer,
    rock_cache: Vec<u8>,
    nutrient_buffer: wgpu::Buffer,
    effect_buffer: wgpu::Buffer,
    uniform_buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    cell_capacity: u32,
    bond_capacity: u32,
    rock_capacity: u32,
    nutrient_capacity: u32,
    effect_capacity: u32,
    postprocess: PostProcess,
    creature_scale: f32,
    color_mode: f32,
    prev_color_mode: f32,
    color_blend: f32,
    focus_fade: f32,
    focus_target: f32,
    last_render_time: f32,
    habitat_mode: f32,
    shock_dim: f32,
    shock_mutagen: f32,
    night: f32,
    vents: [[f32; 4]; 4],
}

#[wasm_bindgen]
impl WebGpuRenderer {
    pub async fn create(canvas: HtmlCanvasElement) -> Result<WebGpuRenderer, JsValue> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::BROWSER_WEBGPU,
            flags: wgpu::InstanceFlags::default(),
            memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
            backend_options: wgpu::BackendOptions::default(),
            display: None,
        });

        let canvas_handle = unsafe {
            raw_window_handle::WebCanvasWindowHandle::new(std::ptr::NonNull::new_unchecked(
                &canvas as *const _ as *mut std::ffi::c_void,
            ))
        };
        let surface = unsafe {
            instance
                .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                    raw_display_handle: Some(raw_window_handle::RawDisplayHandle::Web(
                        raw_window_handle::WebDisplayHandle::new(),
                    )),
                    raw_window_handle: raw_window_handle::RawWindowHandle::WebCanvas(canvas_handle),
                })
                .map_err(|e| JsValue::from_str(&format!("Failed to create surface: {e:?}")))?
        };

        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            })
            .await
            .map_err(|e| JsValue::from_str(&format!("Failed to find WebGPU adapter: {e:?}")))?;

        let (device, queue) = Self::request_device_with_downlevel(&adapter).await?;
        device.on_uncaptured_error(Arc::new(|err| {
            web_sys::console::error_1(&JsValue::from_str(&format!(
                "WebGPU uncaptured error: {err}"
            )));
        }));

        let device_lost = Arc::new(AtomicBool::new(false));
        let lost_flag = Arc::clone(&device_lost);
        device.set_device_lost_callback(move |reason, message| {
            lost_flag.store(true, Ordering::Release);
            web_sys::console::error_1(&JsValue::from_str(&format!(
                "WebGPU device lost ({reason:?}): {message}"
            )));
        });

        let surface_caps = surface.get_capabilities(&adapter);
        let surface_format = surface_caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .or_else(|| surface_caps.formats.first().copied())
            .ok_or_else(|| JsValue::from_str("WebGPU surface reports no supported formats"))?;

        let alpha_mode = if surface_caps
            .alpha_modes
            .contains(&wgpu::CompositeAlphaMode::Opaque)
        {
            wgpu::CompositeAlphaMode::Opaque
        } else {
            surface_caps
                .alpha_modes
                .first()
                .copied()
                .unwrap_or(wgpu::CompositeAlphaMode::Auto)
        };

        let max_dim = device.limits().max_texture_dimension_2d.max(1);
        let width = canvas.width().max(1).min(max_dim);
        let height = canvas.height().max(1).min(max_dim);

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: surface_format,
            width,
            height,
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Evo Microscopy Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shader.wgsl").into()),
        });

        let uniforms = SimulationUniforms {
            world_size: 800.0,
            interpolation_factor: 0.0,
            camera_zoom: 1.32,
            camera_x: 0.0,
            camera_y: 0.0,
            creature_scale: 1.0,
            color_mode: 0.0,
            aspect: width as f32 / height.max(1) as f32,
            time: 0.0,
            habitat_mode: 0.0,
            shock_dim: 0.0,
            shock_mutagen: 0.0,
            night: 0.0,
            _pad: [0.0; 3],
            vents: [[0.0; 4]; 4],
            prev_color_mode: 0.0,
            color_blend: 1.0,
            focus_fade: 1.0,
            px_world: 1.0,
        };

        let uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Uniform Buffer"),
            contents: bytemuck::cast_slice(&[uniforms]),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
            label: Some("Uniform Bind Group Layout"),
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            layout: &bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            }],
            label: Some("Uniform Bind Group"),
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Evo Pipeline Layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });

        let additive_blend = Some(wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent::OVER,
        });
        let premul_blend = Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);

        let cell_attributes = [
            wgpu::VertexAttribute {
                offset: 0,
                shader_location: 0,
                format: wgpu::VertexFormat::Float32x2,
            },
            wgpu::VertexAttribute {
                offset: 8,
                shader_location: 1,
                format: wgpu::VertexFormat::Float32x2,
            },
            wgpu::VertexAttribute {
                offset: 16,
                shader_location: 2,
                format: wgpu::VertexFormat::Float32,
            },
            wgpu::VertexAttribute {
                offset: 20,
                shader_location: 3,
                format: wgpu::VertexFormat::Float32x3,
            },
            wgpu::VertexAttribute {
                offset: 32,
                shader_location: 4,
                format: wgpu::VertexFormat::Float32,
            },
            wgpu::VertexAttribute {
                offset: 36,
                shader_location: 5,
                format: wgpu::VertexFormat::Float32,
            },
            wgpu::VertexAttribute {
                offset: 40,
                shader_location: 6,
                format: wgpu::VertexFormat::Float32,
            },
            wgpu::VertexAttribute {
                offset: 44,
                shader_location: 7,
                format: wgpu::VertexFormat::Float32,
            },
            wgpu::VertexAttribute {
                offset: 48,
                shader_location: 8,
                format: wgpu::VertexFormat::Float32,
            },
            wgpu::VertexAttribute {
                offset: 52,
                shader_location: 9,
                format: wgpu::VertexFormat::Float32,
            },
            wgpu::VertexAttribute {
                offset: 56,
                shader_location: 10,
                format: wgpu::VertexFormat::Float32,
            },
            wgpu::VertexAttribute {
                offset: 60,
                shader_location: 11,
                format: wgpu::VertexFormat::Float32,
            },
            wgpu::VertexAttribute {
                offset: 64,
                shader_location: 12,
                format: wgpu::VertexFormat::Float32x4,
            },
            wgpu::VertexAttribute {
                offset: 80,
                shader_location: 13,
                format: wgpu::VertexFormat::Float32x4,
            },
            wgpu::VertexAttribute {
                offset: 96,
                shader_location: 14,
                format: wgpu::VertexFormat::Float32x4,
            },
        ];
        let bond_attributes = [
            wgpu::VertexAttribute {
                offset: 0,
                shader_location: 0,
                format: wgpu::VertexFormat::Float32x4,
            },
            wgpu::VertexAttribute {
                offset: 16,
                shader_location: 1,
                format: wgpu::VertexFormat::Float32x4,
            },
            wgpu::VertexAttribute {
                offset: 32,
                shader_location: 2,
                format: wgpu::VertexFormat::Float32x4,
            },
        ];
        let vec4_attr = [wgpu::VertexAttribute {
            offset: 0,
            shader_location: 0,
            format: wgpu::VertexFormat::Float32x4,
        }];
        let two_vec4_attrs = [
            wgpu::VertexAttribute {
                offset: 0,
                shader_location: 0,
                format: wgpu::VertexFormat::Float32x4,
            },
            wgpu::VertexAttribute {
                offset: 16,
                shader_location: 1,
                format: wgpu::VertexFormat::Float32x4,
            },
        ];

        let make_pipeline = |label: &str,
                             vs: &str,
                             fs: &str,
                             layout: &wgpu::PipelineLayout,
                             buffers: &[wgpu::VertexBufferLayout<'_>],
                             blend: Option<wgpu::BlendState>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vs),
                    buffers,
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: HDR_FORMAT,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };

        let backdrop_pipeline = make_pipeline(
            "Backdrop Pipeline",
            "backdrop_vs",
            "backdrop_fs",
            &pipeline_layout,
            &[],
            None,
        );
        let rock_pipeline = make_pipeline(
            "Rock Pipeline",
            "rock_vs",
            "rock_fs",
            &pipeline_layout,
            &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<RockInstance>() as wgpu::BufferAddress,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &vec4_attr,
            }],
            premul_blend,
        );
        let mote_pipeline = make_pipeline(
            "Mote Pipeline",
            "mote_vs",
            "mote_fs",
            &pipeline_layout,
            &[],
            additive_blend,
        );
        let nutrient_pipeline = make_pipeline(
            "Nutrient Pipeline",
            "nutrient_vs",
            "nutrient_fs",
            &pipeline_layout,
            &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<NutrientInstance>() as wgpu::BufferAddress,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &vec4_attr,
            }],
            additive_blend,
        );
        let wake_pipeline = make_pipeline(
            "Wake Pipeline",
            "wake_vs",
            "wake_fs",
            &pipeline_layout,
            &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<CellInstance>() as wgpu::BufferAddress,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &cell_attributes,
            }],
            additive_blend,
        );
        let bond_pipeline = make_pipeline(
            "Bond Pipeline",
            "bond_vs",
            "bond_fs",
            &pipeline_layout,
            &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<BondInstance>() as wgpu::BufferAddress,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &bond_attributes,
            }],
            premul_blend,
        );
        let cell_pipeline = make_pipeline(
            "Cell Pipeline",
            "cell_vs",
            "cell_fs",
            &pipeline_layout,
            &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<CellInstance>() as wgpu::BufferAddress,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &cell_attributes,
            }],
            premul_blend,
        );
        let effect_pipeline = make_pipeline(
            "Effect Pipeline",
            "effect_vs",
            "effect_fs",
            &pipeline_layout,
            &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<EffectInstance>() as wgpu::BufferAddress,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &two_vec4_attrs,
            }],
            additive_blend,
        );

        let cell_capacity = 4096u32;
        let bond_capacity = 4096u32;
        let rock_capacity = 32u32;
        let nutrient_capacity = 512u32;
        let effect_capacity = 512u32;

        let has_storage = device.limits().max_storage_buffers_per_shader_stage > 0;
        let cell_usage = instance_usage(has_storage);
        let cell_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Cell Buffer"),
            contents: bytemuck::cast_slice(&vec![CellInstance::zeroed(); cell_capacity as usize]),
            usage: cell_usage,
        });
        let bond_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Bond Buffer"),
            contents: bytemuck::cast_slice(&vec![BondInstance::zeroed(); bond_capacity as usize]),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        let rock_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Rock Buffer"),
            contents: bytemuck::cast_slice(&vec![RockInstance::zeroed(); rock_capacity as usize]),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        let nutrient_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Nutrient Buffer"),
            contents: bytemuck::cast_slice(&vec![
                NutrientInstance::zeroed();
                nutrient_capacity as usize
            ]),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        let effect_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Effect Buffer"),
            contents: bytemuck::cast_slice(&vec![
                EffectInstance::zeroed();
                effect_capacity as usize
            ]),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });

        let bodies = has_storage.then(|| {
            let cells_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("Body Cells Layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("Body Pipeline Layout"),
                bind_group_layouts: &[Some(&bind_group_layout), Some(&cells_layout)],
                immediate_size: 0,
            });
            let instances = [wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<BodyInstance>() as wgpu::BufferAddress,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &vec4_attr,
            }];
            let pipeline =
                |label, fs| make_pipeline(label, "body_vs", fs, &layout, &instances, premul_blend);
            let capacity = 512u32;
            BodyRenderer {
                membrane_pipeline: pipeline("Body Membrane Pipeline", "body_fs"),
                gloss_pipeline: pipeline("Body Gloss Pipeline", "body_gloss_fs"),
                cells_bind_group: bind_cells(&device, &cells_layout, &cell_buffer),
                cells_layout,
                buffer: device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("Body Buffer"),
                    size: capacity as u64 * std::mem::size_of::<BodyInstance>() as u64,
                    usage: instance_usage(false),
                    mapped_at_creation: false,
                }),
                capacity,
            }
        });

        let postprocess = PostProcess::new(&device, surface_format, (width, height));

        Ok(WebGpuRenderer {
            device,
            queue,
            surface,
            config,
            device_lost,
            backdrop_pipeline,
            rock_pipeline,
            mote_pipeline,
            nutrient_pipeline,
            wake_pipeline,
            bond_pipeline,
            cell_pipeline,
            effect_pipeline,
            bodies,
            cell_buffer,
            bond_buffer,
            rock_buffer,
            rock_cache: Vec::new(),
            nutrient_buffer,
            effect_buffer,
            uniform_buffer,
            bind_group,
            cell_capacity,
            bond_capacity,
            rock_capacity,
            nutrient_capacity,
            effect_capacity,
            postprocess,
            creature_scale: 1.0,
            color_mode: 0.0,
            prev_color_mode: 0.0,
            color_blend: 1.0,
            focus_fade: 0.0,
            focus_target: 0.0,
            last_render_time: -1.0,
            habitat_mode: 0.0,
            shock_dim: 0.0,
            shock_mutagen: 0.0,
            night: 0.0,
            vents: [[0.0; 4]; 4],
        })
    }

    async fn request_device_with_downlevel(
        adapter: &wgpu::Adapter,
    ) -> Result<(wgpu::Device, wgpu::Queue), JsValue> {
        let adapter_limits = adapter.limits();
        let downlevel = wgpu::DeviceDescriptor {
            label: Some("Evo Device"),
            required_limits: wgpu::Limits::downlevel_defaults()
                .using_resolution(adapter_limits.clone()),
            ..Default::default()
        };
        if let Ok(pair) = adapter.request_device(&downlevel).await {
            return Ok(pair);
        }
        let webgl2_downlevel = wgpu::DeviceDescriptor {
            label: Some("Evo Device (Downlevel)"),
            required_limits: wgpu::Limits::downlevel_webgl2_defaults()
                .using_resolution(adapter_limits),
            ..Default::default()
        };
        adapter
            .request_device(&webgl2_downlevel)
            .await
            .map_err(|e| JsValue::from_str(&format!("Failed to get device: {e:?}")))
    }

    pub fn is_device_lost(&self) -> bool {
        self.device_lost.load(Ordering::Acquire)
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if self.device_lost.load(Ordering::Acquire) {
            return;
        }
        if width > 0 && height > 0 {
            let max_dim = self.device.limits().max_texture_dimension_2d.max(1);
            let width = width.min(max_dim);
            let height = height.min(max_dim);
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&self.device, &self.config);
            self.postprocess.resize(&self.device, (width, height));
        }
    }

    pub fn set_visual_params(&mut self, glow: f32, trails: f32, brightness: f32, size: f32) {
        self.creature_scale = size;
        if !self.device_lost.load(Ordering::Acquire) {
            self.postprocess
                .set_params(&self.queue, glow, trails, brightness);
        }
    }

    pub fn set_color_mode(&mut self, mode: u32) {
        let next = mode as f32;
        if (next - self.color_mode).abs() > 0.01 {
            self.prev_color_mode = self.color_mode;
            self.color_mode = next;
            self.color_blend = 0.0;
        }
    }

    /// Smoothly fade the optical reticle & clade dimming in (`active = true`) or out (`false`).
    pub fn set_focus_active(&mut self, active: bool) {
        self.focus_target = if active { 1.0 } else { 0.0 };
        if active && self.focus_fade > 0.99 {
            // Restart subtle pulse when switching between specimens/clades.
            self.focus_fade = 0.0;
        }
    }

    pub fn set_habitat_mode(&mut self, habitat: u32) {
        self.habitat_mode = habitat as f32;
        self.rock_cache.clear();
        self.postprocess.reset_trails();
    }

    /// Updates up to 4 hydrothermal vents `[world_x, world_y, strength, phase]`,
    /// zero-filling missing slots.
    pub fn set_vents(&mut self, vents: &[f32]) {
        let mut packed = [[0.0f32; 4]; 4];
        for (slot, chunk) in packed.iter_mut().zip(vents.chunks_exact(4)) {
            slot.copy_from_slice(chunk);
        }
        self.vents = packed;
    }

    pub fn set_shock_visuals(&mut self, dim: f32, mutagen: f32) {
        self.shock_dim = dim.clamp(0.0, 1.0);
        self.shock_mutagen = mutagen.clamp(0.0, 1.0);
    }

    /// How dark to draw the natural day, `0.0` (noon) to `1.0` (midnight).
    pub fn set_night(&mut self, night: f32) {
        self.night = night.clamp(0.0, 1.0);
    }

    pub fn reset_trails(&mut self) {
        self.postprocess.reset_trails();
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        cells_ptr: *const f32,
        cell_count: u32,
        bodies_ptr: *const f32,
        body_count: u32,
        bonds_ptr: *const f32,
        bond_count: u32,
        rocks_ptr: *const f32,
        rock_count: u32,
        nutrients_ptr: *const f32,
        nutrient_count: u32,
        effects_ptr: *const f32,
        effect_count: u32,
        world_size: f32,
        interpolation_factor: f32,
        camera_zoom: f32,
        camera_x: f32,
        camera_y: f32,
        time: f32,
    ) {
        if self.device_lost.load(Ordering::Acquire) {
            return;
        }

        let dt = if self.last_render_time >= 0.0 {
            (time - self.last_render_time).clamp(0.0, 0.1)
        } else {
            0.016
        };
        self.last_render_time = time;
        if self.color_blend < 1.0 {
            self.color_blend = (self.color_blend + dt / 0.48).min(1.0);
        }
        if (self.focus_fade - self.focus_target).abs() > 0.001 {
            let dur = if self.focus_target > self.focus_fade {
                0.30
            } else {
                0.28
            };
            let step = dt / dur;
            if self.focus_target > self.focus_fade {
                self.focus_fade = (self.focus_fade + step).min(self.focus_target);
            } else {
                self.focus_fade = (self.focus_fade - step).max(self.focus_target);
            }
        }

        let aspect = self.config.width as f32 / self.config.height.max(1) as f32;
        self.postprocess.set_frame_state(
            &self.queue,
            time,
            camera_zoom,
            camera_x,
            camera_y,
            aspect,
        );

        let uniforms = SimulationUniforms {
            world_size,
            interpolation_factor,
            camera_zoom,
            camera_x,
            camera_y,
            creature_scale: self.creature_scale,
            color_mode: self.color_mode,
            aspect,
            time,
            habitat_mode: self.habitat_mode,
            shock_dim: self.shock_dim,
            shock_mutagen: self.shock_mutagen,
            night: self.night,
            _pad: [0.0; 3],
            vents: self.vents,
            prev_color_mode: self.prev_color_mode,
            color_blend: self.color_blend,
            focus_fade: self.focus_fade,
            px_world: world_size
                / (camera_zoom * aspect.min(1.0) * self.config.height.max(1) as f32).max(1.0),
        };
        self.queue
            .write_buffer(&self.uniform_buffer, 0, bytemuck::cast_slice(&[uniforms]));

        let old_cell_capacity = self.cell_capacity;
        upload_slice::<CellInstance>(
            &self.device,
            &self.queue,
            &mut self.cell_buffer,
            &mut self.cell_capacity,
            "Cell Buffer",
            cells_ptr,
            cell_count,
            FLOATS_PER_CELL as u32,
            instance_usage(self.bodies.is_some()),
        );
        if let Some(bodies) = &mut self.bodies {
            if self.cell_capacity != old_cell_capacity {
                bodies.cells_bind_group =
                    bind_cells(&self.device, &bodies.cells_layout, &self.cell_buffer);
            }
            upload_slice::<BodyInstance>(
                &self.device,
                &self.queue,
                &mut bodies.buffer,
                &mut bodies.capacity,
                "Body Buffer",
                bodies_ptr,
                body_count,
                FLOATS_PER_BODY as u32,
                instance_usage(false),
            );
        }
        upload_slice::<BondInstance>(
            &self.device,
            &self.queue,
            &mut self.bond_buffer,
            &mut self.bond_capacity,
            "Bond Buffer",
            bonds_ptr,
            bond_count,
            FLOATS_PER_BOND as u32,
            instance_usage(false),
        );
        // Cache static rock buffer contents to skip redundant queue uploads every frame.
        if rock_count > 0 && !rocks_ptr.is_null() {
            let byte_len =
                (rock_count * FLOATS_PER_ROCK as u32) as usize * std::mem::size_of::<f32>();
            let raw_bytes = unsafe { std::slice::from_raw_parts(rocks_ptr as *const u8, byte_len) };
            if rock_count > self.rock_capacity || self.rock_cache.as_slice() != raw_bytes {
                upload_slice::<RockInstance>(
                    &self.device,
                    &self.queue,
                    &mut self.rock_buffer,
                    &mut self.rock_capacity,
                    "Rock Buffer",
                    rocks_ptr,
                    rock_count,
                    FLOATS_PER_ROCK as u32,
                    instance_usage(false),
                );
                self.rock_cache.clear();
                self.rock_cache.extend_from_slice(raw_bytes);
            }
        }
        upload_slice::<NutrientInstance>(
            &self.device,
            &self.queue,
            &mut self.nutrient_buffer,
            &mut self.nutrient_capacity,
            "Nutrient Buffer",
            nutrients_ptr,
            nutrient_count,
            FLOATS_PER_NUTRIENT as u32,
            instance_usage(false),
        );
        upload_slice::<EffectInstance>(
            &self.device,
            &self.queue,
            &mut self.effect_buffer,
            &mut self.effect_capacity,
            "Effect Buffer",
            effects_ptr,
            effect_count,
            FLOATS_PER_EFFECT as u32,
            instance_usage(false),
        );

        let mut reconfigure_after_present = false;
        let output = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) => t,
            wgpu::CurrentSurfaceTexture::Suboptimal(t) => {
                reconfigure_after_present = true;
                t
            }
            wgpu::CurrentSurfaceTexture::Outdated
            | wgpu::CurrentSurfaceTexture::Lost
            | wgpu::CurrentSurfaceTexture::Timeout => {
                self.surface.configure(&self.device, &self.config);
                return;
            }
            wgpu::CurrentSurfaceTexture::Occluded | wgpu::CurrentSurfaceTexture::Validation => {
                return;
            }
        };
        let view = output
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Evo Microscopy Encoder"),
            });

        // Pass 1: World-reprojected half-res wake trails (or full clear after reset/resize).
        self.postprocess.advance_trails(&mut encoder);
        if cell_count > 0 {
            let mut trail_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Wake Trail Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: self.postprocess.trail_dst_view(),
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });
            trail_pass.set_pipeline(&self.wake_pipeline);
            trail_pass.set_bind_group(0, &self.bind_group, &[]);
            trail_pass.set_vertex_buffer(0, self.cell_buffer.slice(..));
            trail_pass.draw(0..6, 0..cell_count);
        }

        // Pass 2: Half-resolution habitat backdrop (light shafts, caustics, ridges, live vent plumes).
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Backdrop Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: self.postprocess.backdrop_view(),
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.backdrop_pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.draw(0..3, 0..1);
        }

        // Pass 3: Full-resolution HDR dark-field microscopy scene.
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Microscopy Scene Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: self.postprocess.scene_view(),
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });

            // 1) Aquatic habitat backdrop, enlarged (uses PostProcess group 0 layout).
            self.postprocess.draw_backdrop_into_scene(&mut pass);

            // Bind shared simulation uniforms once for all scene pipelines sharing this layout.
            pass.set_bind_group(0, &self.bind_group, &[]);

            // 2) Parallax marine snow.
            pass.set_pipeline(&self.mote_pipeline);
            pass.draw(0..6, 0..240);

            // 3) Sculpted basalt reef obstacles.
            if rock_count > 0 {
                pass.set_pipeline(&self.rock_pipeline);
                pass.set_vertex_buffer(0, self.rock_buffer.slice(..));
                pass.draw(0..6, 0..rock_count);
            }

            // 4) Drifting organic nutrient particles.
            if nutrient_count > 0 {
                pass.set_pipeline(&self.nutrient_pipeline);
                pass.set_vertex_buffer(0, self.nutrient_buffer.slice(..));
                pass.draw(0..6, 0..nutrient_count);
            }

            // 5) Soft hue-preserving compressed fluid wakes (uses PostProcess group 0 layout).
            self.postprocess.draw_trails_into_scene(&mut pass);

            if bond_count > 0 || cell_count > 0 || effect_count > 0 {
                pass.set_bind_group(0, &self.bind_group, &[]);
            }

            // 6) Translucent bodies: one fused membrane per organism.
            let bodies = self.bodies.as_ref().filter(|_| body_count > 0);
            if let Some(b) = bodies {
                pass.set_bind_group(1, &b.cells_bind_group, &[]);
                pass.set_pipeline(&b.membrane_pipeline);
                pass.set_vertex_buffer(0, b.buffer.slice(..));
                pass.draw(0..6, 0..body_count);
            }

            // 7) Nerve cords, then organs (Core / Photo / Flagellum / Eye / Jaw / Armor).
            if bond_count > 0 {
                pass.set_pipeline(&self.bond_pipeline);
                pass.set_vertex_buffer(0, self.bond_buffer.slice(..));
                pass.draw(0..6, 0..bond_count);
            }
            if cell_count > 0 {
                pass.set_pipeline(&self.cell_pipeline);
                pass.set_vertex_buffer(0, self.cell_buffer.slice(..));
                pass.draw(0..6, 0..cell_count);
            }

            // 8) Wet sheen over the organs, seating them inside the body.
            if let Some(b) = bodies {
                pass.set_pipeline(&b.gloss_pipeline);
                pass.set_vertex_buffer(0, b.buffer.slice(..));
                pass.draw(0..6, 0..body_count);
            }

            // 9) Microscopic biological events (lysis sprays, feeding siphons, mitosis tethers, armor deflections, speciation halos).
            if effect_count > 0 {
                pass.set_pipeline(&self.effect_pipeline);
                pass.set_vertex_buffer(0, self.effect_buffer.slice(..));
                pass.draw(0..6, 0..effect_count);
            }
        }

        // Pass 4: 3-tier multi-scale bloom + AgX Punchy filmic tonemap.
        self.postprocess.run(&mut encoder, &view);

        self.queue.submit(std::iter::once(encoder.finish()));
        output.present();
        if reconfigure_after_present {
            self.surface.configure(&self.device, &self.config);
        }
    }
}

/// Usage flags for a per-frame instance buffer, optionally also readable as storage.
fn instance_usage(storage: bool) -> wgpu::BufferUsages {
    let base = wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST;
    if storage {
        base | wgpu::BufferUsages::STORAGE
    } else {
        base
    }
}

fn bind_cells(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    cells: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Body Cells Bind Group"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: cells.as_entire_binding(),
        }],
    })
}

#[allow(clippy::too_many_arguments)]
fn upload_slice<T: Pod>(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    buffer: &mut wgpu::Buffer,
    capacity: &mut u32,
    label: &str,
    ptr: *const f32,
    count: u32,
    floats_per_item: u32,
    usage: wgpu::BufferUsages,
) {
    if count == 0 || ptr.is_null() {
        return;
    }
    if count > *capacity {
        let new_cap = count.next_power_of_two();
        *buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: new_cap as u64 * std::mem::size_of::<T>() as u64,
            usage,
            mapped_at_creation: false,
        });
        *capacity = new_cap;
    }
    let data = unsafe { std::slice::from_raw_parts(ptr, (count * floats_per_item) as usize) };
    let typed: &[T] = bytemuck::cast_slice(data);
    queue.write_buffer(buffer, 0, bytemuck::cast_slice(typed));
}
