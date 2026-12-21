use bytemuck::{Pod, Zeroable};
use wasm_bindgen::prelude::*;
use wgpu::util::DeviceExt;

use super::postprocess::{PostProcess, HDR_FORMAT};

/// Instance data for each organism (64 bytes = 16 floats).
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct Instance {
    prev_curr_pos: [f32; 4], // xy = prev_pos, zw = curr_pos
    radius_color: [f32; 4],  // x = radius, yzw = color (rgb)
    traits_a: [f32; 4],      // x=health, y=diet, z=speed_norm, w=sense_norm
    traits_b: [f32; 4],      // x=armor, y=social, z=birth_progress, w=highlight
}

/// Instance data for each food patch (20 bytes = 5 floats): x, y, radius, intensity, kind.
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct FoodInstance {
    data: [f32; 4],
    kind: f32,
}

/// Instance data for each transient effect (32 bytes = 8 floats).
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct EffectInstance {
    a: [f32; 4], // x, y, aux_x, aux_y
    b: [f32; 4], // life, life_step, kind, hue
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct SimulationUniforms {
    world_size: f32,
    interpolation_factor: f32,
    camera_zoom: f32,
    camera_x: f32,
    camera_y: f32,
    creature_scale: f32,
    color_mode: f32,
    aspect: f32,
    time: f32,
    biome_mode: f32,
    shock_famine: f32,
    shock_mutagen: f32,
}

#[wasm_bindgen]
pub struct WebGpuRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    backdrop_pipeline: wgpu::RenderPipeline,
    wake_pipeline: wgpu::RenderPipeline,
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
    creature_scale: f32,
    color_mode: f32,
    biome_mode: f32,
    shock_famine: f32,
    shock_mutagen: f32,
}

#[wasm_bindgen]
impl WebGpuRenderer {
    pub async fn create(canvas: web_sys::HtmlCanvasElement) -> Result<WebGpuRenderer, JsValue> {
        let width = canvas.width();
        let height = canvas.height();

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
                .map_err(|e| JsValue::from_str(&format!("Failed to create surface: {:?}", e)))?
        };

        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            })
            .await
            .map_err(|e| JsValue::from_str(&format!("Failed to find adapter: {:?}", e)))?;

        let (device, queue) = Self::request_device_with_downlevel(&adapter).await?;
        device.on_uncaptured_error(std::sync::Arc::new(|err| {
            web_sys::console::error_1(&JsValue::from_str(&format!("WebGPU error: {err}")));
        }));

        let max_dim = device.limits().max_texture_dimension_2d.max(1);
        let width = width.clamp(1, max_dim);
        let height = height.clamp(1, max_dim);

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

        let uniforms = SimulationUniforms {
            world_size: 1000.0,
            interpolation_factor: 0.0,
            camera_zoom: 1.0,
            camera_x: 0.0,
            camera_y: 0.0,
            creature_scale: 0.62,
            color_mode: 0.0,
            aspect: width as f32 / height.max(1) as f32,
            time: 0.0,
            biome_mode: 0.0,
            shock_famine: 0.0,
            shock_mutagen: 0.0,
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

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shader.wgsl").into()),
        });

        let render_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("Render Pipeline Layout"),
                bind_group_layouts: &[Some(&bind_group_layout)],
                immediate_size: 0,
            });

        let additive_blend = Some(wgpu::BlendState {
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
        });

        let instance_attributes = [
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
            wgpu::VertexAttribute {
                offset: 48,
                shader_location: 3,
                format: wgpu::VertexFormat::Float32x4,
            },
        ];

        let backdrop_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Backdrop Pipeline"),
            layout: Some(&render_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("backdrop_vs"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("backdrop_fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: HDR_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let wake_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Wake Pipeline"),
            layout: Some(&render_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("wake_vs"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Instance>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &instance_attributes,
                }],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("wake_fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: HDR_FORMAT,
                    blend: additive_blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let render_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Organism Render Pipeline"),
            layout: Some(&render_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Instance>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &instance_attributes,
                }],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: HDR_FORMAT,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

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
                    blend: additive_blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let food_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Food Pipeline"),
            layout: Some(&render_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("food_vs"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<FoodInstance>() as wgpu::BufferAddress,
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
                            format: wgpu::VertexFormat::Float32,
                        },
                    ],
                }],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("food_fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: HDR_FORMAT,
                    blend: additive_blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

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
                            format: wgpu::VertexFormat::Float32x4,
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
                    blend: additive_blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        const INITIAL_INSTANCE_CAPACITY: usize = 16000;
        let instance_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Instance Buffer"),
            contents: bytemuck::cast_slice(&vec![Instance::zeroed(); INITIAL_INSTANCE_CAPACITY]),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });

        const INITIAL_FOOD_CAPACITY: usize = 64;
        let food_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Food Buffer"),
            contents: bytemuck::cast_slice(&vec![FoodInstance::zeroed(); INITIAL_FOOD_CAPACITY]),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });

        const INITIAL_EFFECT_CAPACITY: usize = 512;
        let effect_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Effect Buffer"),
            contents: bytemuck::cast_slice(&vec![
                EffectInstance::zeroed();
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
            backdrop_pipeline,
            wake_pipeline,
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
            creature_scale: 0.62,
            color_mode: 0.0,
            biome_mode: 0.0,
            shock_famine: 0.0,
            shock_mutagen: 0.0,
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

    pub fn set_visual_params(&mut self, glow: f32, trails: f32, brightness: f32, size: f32) {
        self.creature_scale = size;
        self.postprocess
            .set_params(&self.queue, glow, trails, brightness);
    }

    pub fn set_color_mode(&mut self, mode: u32) {
        self.color_mode = mode as f32;
    }

    pub fn set_biome_mode(&mut self, biome: u32) {
        self.biome_mode = biome as f32;
        self.postprocess.reset_trails();
    }

    pub fn set_shock_visuals(&mut self, famine: f32, mutagen: f32) {
        self.shock_famine = famine.clamp(0.0, 1.0);
        self.shock_mutagen = mutagen.clamp(0.0, 1.0);
    }

    pub fn reset_trails(&mut self) {
        self.postprocess.reset_trails();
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
            biome_mode: self.biome_mode,
            shock_famine: self.shock_famine,
            shock_mutagen: self.shock_mutagen,
        };
        self.queue
            .write_buffer(&self.uniform_buffer, 0, bytemuck::cast_slice(&[uniforms]));

        self.num_instances = entity_count;
        if entity_count > 0 {
            let entity_data =
                unsafe { std::slice::from_raw_parts(entities_ptr, (entity_count * 16) as usize) };
            let instances: &[Instance] = bytemuck::cast_slice(entity_data);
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
            self.queue
                .write_buffer(&self.instance_buffer, 0, bytemuck::cast_slice(instances));
        }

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
                unsafe { std::slice::from_raw_parts(food_ptr, (food_count * 5) as usize) };
            let food_instances: &[FoodInstance] = bytemuck::cast_slice(food_data);
            self.queue
                .write_buffer(&self.food_buffer, 0, bytemuck::cast_slice(food_instances));
        }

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
                unsafe { std::slice::from_raw_parts(effect_ptr, (effect_count * 8) as usize) };
            let effect_instances: &[EffectInstance] = bytemuck::cast_slice(effect_data);
            self.queue.write_buffer(
                &self.effect_buffer,
                0,
                bytemuck::cast_slice(effect_instances),
            );
        }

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

        // Pass 1: Reproject & decay half-res world-space wake trails, then stamp soft wakes.
        self.postprocess.advance_trails(&mut encoder);
        if self.num_instances > 0 {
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
            trail_pass.set_vertex_buffer(0, self.instance_buffer.slice(..));
            trail_pass.draw(0..6, 0..self.num_instances);
        }

        // Pass 2: Freshly cleared full-res HDR scene (no body smearing, no food blowout!).
        {
            let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Scene Pass"),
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

            // 1) World-space living seabed, caustics, current ribbons & biome gradient.
            render_pass.set_pipeline(&self.backdrop_pipeline);
            render_pass.set_bind_group(0, &self.bind_group, &[]);
            render_pass.draw(0..3, 0..1);

            // 2) Multi-depth parallax marine snow.
            const MOTE_COUNT: u32 = 260;
            render_pass.set_pipeline(&self.mote_pipeline);
            render_pass.set_bind_group(0, &self.bind_group, &[]);
            render_pass.draw(0..6, 0..MOTE_COUNT);

            // 3) Crisp FBM algae / hydrothermal vents / carrion wisps.
            if self.num_food > 0 {
                render_pass.set_pipeline(&self.food_pipeline);
                render_pass.set_bind_group(0, &self.bind_group, &[]);
                render_pass.set_vertex_buffer(0, self.food_buffer.slice(..));
                render_pass.draw(0..6, 0..self.num_food);
            }

            // 4) Silky world-space wakes composited softly underneath organisms.
            self.postprocess.draw_trails_into_scene(&mut render_pass);

            // 5) Razor-sharp, continuous-morphology organisms on top.
            if self.num_instances > 0 {
                render_pass.set_pipeline(&self.render_pipeline);
                render_pass.set_bind_group(0, &self.bind_group, &[]);
                render_pass.set_vertex_buffer(0, self.instance_buffer.slice(..));
                render_pass.draw(0..6, 0..self.num_instances);
            }

            // 6) Biological events: predation strikes, fission tethers, mutation glints, shocks.
            if self.num_effects > 0 {
                render_pass.set_pipeline(&self.effect_pipeline);
                render_pass.set_bind_group(0, &self.bind_group, &[]);
                render_pass.set_vertex_buffer(0, self.effect_buffer.slice(..));
                render_pass.draw(0..6, 0..self.num_effects);
            }
        }

        // Pass 3: 3-tier Karis/Jimenez/Gaussian bloom + AgX tonemap into swapchain.
        self.postprocess.run(&mut encoder, &view);

        self.queue.submit(std::iter::once(encoder.finish()));
        output.present();
    }
}
