use bytemuck::{Pod, Zeroable};
use wasm_bindgen::prelude::*;
use wgpu::util::DeviceExt;

use super::postprocess::{PostProcess, HDR_FORMAT};

/// Instance data for each entity (48 bytes each)
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct Instance {
    prev_curr_pos: [f32; 4], // xy = prev_pos, zw = curr_pos
    radius_color: [f32; 4],  // x = radius, yzw = color (rgb)
    // x = health (0..1), y = movement-style id (0..4), z = speed gene (0..1),
    // w = sense-radius gene (0..1) — drive the body-plan shaping in the shader.
    state: [f32; 4],
}

/// Instance data for each food patch (16 bytes each): x, y, radius, intensity.
/// Layout matches the packed `[f32; 4]` buffer from `update_food_buffer`.
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct FoodInstance {
    data: [f32; 4],
}

/// Instance data for each transient visual effect (24 bytes). Layout matches the
/// packed `update_effect_buffer` output: `a` = (x, y, base_radius, life), `b` =
/// (life_step, kind).
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct EffectInstance {
    a: [f32; 4],
    b: [f32; 2],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct SimulationUniforms {
    world_size: f32,
    interpolation_factor: f32,
    camera_zoom: f32,
    camera_x: f32,
    camera_y: f32,
    creature_scale: f32, // global creature-size multiplier ("Size" slider)
    color_mode: f32,     // trait lens: 0=lineage, 1=speed, 2=health, 3=behaviour
    aspect: f32,         // viewport width / height so circles stay round on any screen
    time: f32,           // elapsed seconds for subtle swimming undulation & food shimmer
    _pad1: f32,
    _pad2: f32,
    _pad3: f32,
}

#[wasm_bindgen]
pub struct WebGpuRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    render_pipeline: wgpu::RenderPipeline,
    mote_pipeline: wgpu::RenderPipeline,
    food_pipeline: wgpu::RenderPipeline,
    effect_pipeline: wgpu::RenderPipeline,
    instance_buffer: wgpu::Buffer,
    food_buffer: wgpu::Buffer,
    effect_buffer: wgpu::Buffer,
    uniform_buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    num_instances: u32,
    instance_capacity: u32,
    num_food: u32,
    food_capacity: u32,
    num_effects: u32,
    effect_capacity: u32,
    postprocess: PostProcess,
    /// Global creature-size multiplier ("Size" slider), written into the sim
    /// uniforms each frame. Post params (glow/trails/brightness) live in
    /// `postprocess`; see `set_visual_params`.
    creature_scale: f32,
    /// Trait lens (0=lineage, 1=speed, 2=health, 3=behaviour) — recolours the
    /// swarm by a chosen trait. See `set_color_mode`.
    color_mode: f32,
}

#[wasm_bindgen]
impl WebGpuRenderer {
    pub async fn create(canvas: web_sys::HtmlCanvasElement) -> Result<WebGpuRenderer, JsValue> {
        let width = canvas.width();
        let height = canvas.height();

        // Create wgpu instance with WebGPU backend
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::BROWSER_WEBGPU,
            flags: wgpu::InstanceFlags::default(),
            memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
            backend_options: wgpu::BackendOptions::default(),
            display: None,
        });

        // Create surface using raw-window-handle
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
                .map_err(|e| JsValue::from_str(&format!("Failed to create surface: {:?}", e)))?
        };

        // Request adapter
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            })
            .await
            .map_err(|e| JsValue::from_str(&format!("Failed to find adapter: {:?}", e)))?;

        // Request device with downlevel limits so lower-end adapters degrade
        // gracefully instead of failing on high default limits.
        let (device, queue) = Self::request_device_with_downlevel(&adapter).await?;

        let max_dim = device.limits().max_texture_dimension_2d.max(1);
        let width = width.clamp(1, max_dim);
        let height = height.clamp(1, max_dim);

        // Configure surface
        let surface_caps = surface.get_capabilities(&adapter);
        let default_format = surface_caps
            .formats
            .first()
            .copied()
            .ok_or_else(|| JsValue::from_str("No compatible surface format"))?;
        let surface_format = surface_caps
            .formats
            .iter()
            .find(|f| !f.is_srgb())
            .copied()
            .unwrap_or(default_format);
        let present_mode = surface_caps
            .present_modes
            .first()
            .copied()
            .unwrap_or(wgpu::PresentMode::Fifo);
        let alpha_mode = surface_caps
            .alpha_modes
            .first()
            .copied()
            .unwrap_or(wgpu::CompositeAlphaMode::Auto);

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: surface_format,
            width,
            height,
            present_mode,
            alpha_mode,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        // Create uniforms
        let uniforms = SimulationUniforms {
            world_size: 1000.0, // Default, will be updated
            interpolation_factor: 0.0,
            camera_zoom: 1.0,
            camera_x: 0.0,
            camera_y: 0.0,
            creature_scale: 0.2,
            color_mode: 0.0,
            aspect: width as f32 / height.max(1) as f32,
            time: 0.0,
            _pad1: 0.0,
            _pad2: 0.0,
            _pad3: 0.0,
        };

        let uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Simulation Uniform Buffer"),
            contents: bytemuck::cast_slice(&[uniforms]),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Simulation Bind Group Layout"),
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
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Simulation Bind Group"),
            layout: &bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buffer.as_entire_binding(),
            }],
        });

        // Create shader
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shader.wgsl").into()),
        });

        // Create pipeline layout
        let render_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("Render Pipeline Layout"),
                bind_group_layouts: &[Some(&bind_group_layout)],
                immediate_size: 0,
            });

        // Create render pipeline with instanced rendering
        let render_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Render Pipeline"),
            layout: Some(&render_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Instance>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &[
                        wgpu::VertexAttribute {
                            offset: 0,
                            shader_location: 0,
                            format: wgpu::VertexFormat::Float32x4, // prev_curr_pos
                        },
                        wgpu::VertexAttribute {
                            offset: 16,
                            shader_location: 1,
                            format: wgpu::VertexFormat::Float32x4, // radius_color
                        },
                        wgpu::VertexAttribute {
                            offset: 32,
                            shader_location: 2,
                            format: wgpu::VertexFormat::Float32x4, // state: health, style, speed, sense
                        },
                    ],
                }],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    // Render soft-bodied creatures into the HDR scene with alpha
                    // blending. This preserves colour in dense clusters instead
                    // of additive overlap blowing the colony out to white.
                    format: HDR_FORMAT,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState {
                count: 1,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            multiview_mask: None,
            cache: None,
        });

        // Marine-snow pipeline: zero vertex buffers, drawn purely from
        // instance_index before food and creatures to make the ocean currents
        // subtly visible without stealing bloom.
        let mote_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Mote Pipeline"),
            layout: Some(&render_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("mote_vs"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("mote_fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: HDR_FORMAT,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState {
                count: 1,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            multiview_mask: None,
            cache: None,
        });

        // Food-patch pipeline: same uniforms (world/camera) and additive HDR blend
        // as the creatures, but its own instance layout (one vec4 per patch) and
        // its own dim-teal shader. Drawn into the scene before the particles.
        let food_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Food Pipeline"),
            layout: Some(&render_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("food_vs"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<FoodInstance>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &[wgpu::VertexAttribute {
                        offset: 0,
                        shader_location: 0,
                        format: wgpu::VertexFormat::Float32x4,
                    }],
                }],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("food_fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: HDR_FORMAT,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState {
                count: 1,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            multiview_mask: None,
            cache: None,
        });

        // Effect pipeline: expanding rings/flashes drawn additively into the HDR
        // scene after the creatures. Shares the sim uniforms (world/camera/interp)
        // and has its own instance layout (vec4 + vec2) and shader entries.
        let effect_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Effect Pipeline"),
            layout: Some(&render_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("effect_vs"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<EffectInstance>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &[
                        wgpu::VertexAttribute {
                            offset: 0,
                            shader_location: 0,
                            format: wgpu::VertexFormat::Float32x4,
                        },
                        wgpu::VertexAttribute {
                            offset: 16,
                            shader_location: 1,
                            format: wgpu::VertexFormat::Float32x2,
                        },
                    ],
                }],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("effect_fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: HDR_FORMAT,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState {
                count: 1,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            multiview_mask: None,
            cache: None,
        });

        // Create instance buffer, pre-allocated for an initial capacity (grown on demand).
        const INITIAL_INSTANCE_CAPACITY: usize = 20000;
        let initial_instances = vec![
            Instance {
                prev_curr_pos: [0.0, 0.0, 0.0, 0.0],
                radius_color: [0.0, 0.0, 0.0, 0.0],
                state: [0.0, 0.0, 0.0, 0.0],
            };
            INITIAL_INSTANCE_CAPACITY
        ];

        let instance_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Instance Buffer"),
            contents: bytemuck::cast_slice(&initial_instances),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });

        // Food patches are few (single digits), so a small fixed capacity is plenty.
        const INITIAL_FOOD_CAPACITY: usize = 64;
        let food_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Food Buffer"),
            contents: bytemuck::cast_slice(&vec![
                FoodInstance { data: [0.0; 4] };
                INITIAL_FOOD_CAPACITY
            ]),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });

        // Transient effects are short-lived; a modest fixed capacity is plenty
        // (the sim caps them too). Grown on demand if ever exceeded.
        const INITIAL_EFFECT_CAPACITY: usize = 512;
        let effect_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Effect Buffer"),
            contents: bytemuck::cast_slice(&vec![
                EffectInstance {
                    a: [0.0; 4],
                    b: [0.0; 2]
                };
                INITIAL_EFFECT_CAPACITY
            ]),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });

        let postprocess = PostProcess::new(&device, surface_format, (width, height));

        Ok(WebGpuRenderer {
            device,
            queue,
            surface,
            config,
            render_pipeline,
            mote_pipeline,
            food_pipeline,
            effect_pipeline,
            instance_buffer,
            food_buffer,
            effect_buffer,
            uniform_buffer,
            bind_group,
            num_instances: 0,
            instance_capacity: INITIAL_INSTANCE_CAPACITY as u32,
            num_food: 0,
            food_capacity: INITIAL_FOOD_CAPACITY as u32,
            num_effects: 0,
            effect_capacity: INITIAL_EFFECT_CAPACITY as u32,
            postprocess,
            creature_scale: 0.2,
            color_mode: 0.0,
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
            .map_err(|e| JsValue::from_str(&format!("Failed to get device: {:?}", e)))
    }

    pub fn resize(&mut self, width: u32, height: u32) {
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

    /// Live visual controls, applied immediately so the sliders feel responsive:
    /// `glow` = bloom strength, `trails` = trail persistence, `brightness` =
    /// tonemap exposure, `size` = global creature-size multiplier.
    pub fn set_visual_params(&mut self, glow: f32, trails: f32, brightness: f32, size: f32) {
        self.creature_scale = size;
        self.postprocess
            .set_params(&self.queue, glow, trails, brightness);
    }

    /// Trait lens: recolour the swarm by `mode` (0=lineage hue, 1=speed,
    /// 2=health, 3=behaviour). Applied next frame via the sim uniforms.
    pub fn set_color_mode(&mut self, mode: u32) {
        self.color_mode = mode as f32;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        entities_ptr: *const f32,
        entity_count: u32,
        food_ptr: *const f32,
        food_count: u32,
        effect_ptr: *const f32,
        effect_count: u32,
        world_size: f32,
        interpolation_factor: f32,
        camera_zoom: f32,
        camera_x: f32,
        camera_y: f32,
        time: f32,
    ) {
        if entity_count == 0 {
            return;
        }

        // Update post-process time for the living abyssal backdrop.
        self.postprocess.set_time(&self.queue, time);

        // Update uniforms
        let aspect = self.config.width as f32 / self.config.height.max(1) as f32;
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
            _pad1: 0.0,
            _pad2: 0.0,
            _pad3: 0.0,
        };
        self.queue
            .write_buffer(&self.uniform_buffer, 0, bytemuck::cast_slice(&[uniforms]));

        // The packed buffer's layout is identical to `Instance` (12 f32 =
        // prev_curr_pos[4] + radius_color[4] + state[4]), so reinterpret it
        // directly — no per-frame copy into a Vec<Instance>.
        let entity_data =
            unsafe { std::slice::from_raw_parts(entities_ptr, (entity_count * 12) as usize) };
        let instances: &[Instance] = bytemuck::cast_slice(entity_data);

        // Grow the instance buffer if the population outgrew its capacity.
        if entity_count > self.instance_capacity {
            let new_capacity = entity_count.next_power_of_two();
            self.instance_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Instance Buffer"),
                size: new_capacity as u64 * std::mem::size_of::<Instance>() as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.instance_capacity = new_capacity;
        }

        self.num_instances = entity_count;
        self.queue
            .write_buffer(&self.instance_buffer, 0, bytemuck::cast_slice(instances));

        // Upload food-patch instances (few, fixed layout). Grow if ever needed.
        self.num_food = food_count;
        if food_count > 0 {
            if food_count > self.food_capacity {
                let new_capacity = food_count.next_power_of_two();
                self.food_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("Food Buffer"),
                    size: new_capacity as u64 * std::mem::size_of::<FoodInstance>() as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                self.food_capacity = new_capacity;
            }
            let food_data =
                unsafe { std::slice::from_raw_parts(food_ptr, (food_count * 4) as usize) };
            let food_instances: &[FoodInstance] = bytemuck::cast_slice(food_data);
            self.queue
                .write_buffer(&self.food_buffer, 0, bytemuck::cast_slice(food_instances));
        }

        // Upload effect instances (short-lived, small layout). Grow if ever needed.
        self.num_effects = effect_count;
        if effect_count > 0 {
            if effect_count > self.effect_capacity {
                let new_capacity = effect_count.next_power_of_two();
                self.effect_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("Effect Buffer"),
                    size: new_capacity as u64 * std::mem::size_of::<EffectInstance>() as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                self.effect_capacity = new_capacity;
            }
            let effect_data =
                unsafe { std::slice::from_raw_parts(effect_ptr, (effect_count * 6) as usize) };
            let effect_instances: &[EffectInstance] = bytemuck::cast_slice(effect_data);
            self.queue.write_buffer(
                &self.effect_buffer,
                0,
                bytemuck::cast_slice(effect_instances),
            );
        }

        // Render
        let output = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t)
            | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            _ => return,
        };

        let view = output
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Render Encoder"),
            });

        // Motion trails: decay the persisted HDR scene before drawing this frame's
        // particles, so creature movement leaves glowing comet-like tails that the
        // bloom pass then picks up. (Screen-space — see PostProcess::fade_scene.)
        self.postprocess.fade_scene(&mut encoder);

        {
            // Particles draw additively into the HDR scene target (not the
            // swapchain). LoadOp::Load preserves the faded previous frame so the
            // new particles accumulate on top of the decaying trails.
            let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Scene Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: self.postprocess.scene_view(),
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

            // Subtle deep-sea marine snow first so ocean eddies read quietly
            // behind the nutrient clouds and creatures.
            const MOTE_COUNT: u32 = 220;
            render_pass.set_pipeline(&self.mote_pipeline);
            render_pass.set_bind_group(0, &self.bind_group, &[]);
            render_pass.draw(0..6, 0..MOTE_COUNT);

            // Food patches next, so creatures glow on top of the ambient food.
            if self.num_food > 0 {
                render_pass.set_pipeline(&self.food_pipeline);
                render_pass.set_bind_group(0, &self.bind_group, &[]);
                render_pass.set_vertex_buffer(0, self.food_buffer.slice(..));
                render_pass.draw(0..6, 0..self.num_food);
            }

            render_pass.set_pipeline(&self.render_pipeline);
            render_pass.set_bind_group(0, &self.bind_group, &[]);
            render_pass.set_vertex_buffer(0, self.instance_buffer.slice(..));
            render_pass.draw(0..6, 0..self.num_instances);

            // Effects last, so flashes and shockwaves read on top of the creatures.
            if self.num_effects > 0 {
                render_pass.set_pipeline(&self.effect_pipeline);
                render_pass.set_bind_group(0, &self.bind_group, &[]);
                render_pass.set_vertex_buffer(0, self.effect_buffer.slice(..));
                render_pass.draw(0..6, 0..self.num_effects);
            }
        }

        // Bloom: bright-pass → blur → tonemapped composite into the swapchain.
        self.postprocess.run(&mut encoder, &view);

        self.queue.submit(std::iter::once(encoder.finish()));
        output.present();
    }
}
