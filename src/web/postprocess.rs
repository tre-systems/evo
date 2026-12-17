//! HDR scene target + 3-tier multi-scale bloom + AgX filmic post-processing.
//!
//! Pipeline each frame:
//!   1. `fade_scene` — decay the persisted HDR scene for silky motion ribbons
//!   2. Scene pass — marine snow, food clouds, creatures, transient effects
//!   3. `bright_pass` (Full → 1/2) — 5-tap Karis-averaged soft-knee extraction
//!   4. `downsample` (1/2 → 1/4) + separable Gaussian `blur_h`/`blur_v`
//!   5. `downsample` (1/4 → 1/8) — broad airy atmospheric glow
//!   6. `composite` — multi-scale bloom + abyssal caustic backdrop + AgX + IGN dither

use wgpu::util::DeviceExt;

pub const HDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

struct Targets {
    scene_view: wgpu::TextureView,
    bloom_half_view: wgpu::TextureView,
    bloom_q_a_view: wgpu::TextureView,
    bloom_q_b_view: wgpu::TextureView,
    bloom_eighth_view: wgpu::TextureView,
    scene_bg: wgpu::BindGroup,
    bloom_half_bg: wgpu::BindGroup,
    bloom_q_a_bg: wgpu::BindGroup,
    bloom_q_b_bg: wgpu::BindGroup,
    bloom_pyramid_bg: wgpu::BindGroup,
}

pub struct PostProcess {
    blur_layout: wgpu::BindGroupLayout,
    bloom_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    fade_pipeline: wgpu::RenderPipeline,
    bright_pipeline: wgpu::RenderPipeline,
    downsample_pipeline: wgpu::RenderPipeline,
    blur_h_pipeline: wgpu::RenderPipeline,
    blur_v_pipeline: wgpu::RenderPipeline,
    composite_pipeline: wgpu::RenderPipeline,
    post_buffer: wgpu::Buffer,
    post_bg: wgpu::BindGroup,
    params: [f32; 8],
    targets: Targets,
}

impl PostProcess {
    pub fn new(
        device: &wgpu::Device,
        surface_format: wgpu::TextureFormat,
        size: (u32, u32),
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Post Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../post.wgsl").into()),
        });

        let tex_entry = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };

        let blur_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Post Blur Layout"),
            entries: &[
                tex_entry(0),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let bloom_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Post Bloom Pyramid Layout"),
            entries: &[tex_entry(0), tex_entry(1), tex_entry(2)],
        });

        let post_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Post Params Layout"),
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

        let encode_srgb = if surface_format.is_srgb() { 0.0 } else { 1.0 };
        let params = [0.36f32, 0.835, 0.8, 0.0, encode_srgb, 0.0, 0.0, 0.0];
        let post_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Post Params Buffer"),
            contents: bytemuck::cast_slice(&params),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let post_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Post Params BG"),
            layout: &post_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: post_buffer.as_entire_binding(),
            }],
        });

        let blur_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Post Blur Pipeline Layout"),
            bind_group_layouts: &[Some(&blur_layout)],
            immediate_size: 0,
        });
        let composite_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Post Composite Pipeline Layout"),
            bind_group_layouts: &[
                Some(&blur_layout),
                Some(&bloom_layout),
                None,
                Some(&post_layout),
            ],
            immediate_size: 0,
        });

        let pipeline = |entry: &str, layout: &wgpu::PipelineLayout, format: wgpu::TextureFormat| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("fs_vert"),
                    buffers: &[],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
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
            })
        };

        let bright_pipeline = pipeline("bright_pass", &blur_pl, HDR_FORMAT);
        let downsample_pipeline = pipeline("downsample", &blur_pl, HDR_FORMAT);
        let blur_h_pipeline = pipeline("blur_h", &blur_pl, HDR_FORMAT);
        let blur_v_pipeline = pipeline("blur_v", &blur_pl, HDR_FORMAT);
        let composite_pipeline = pipeline("composite", &composite_pl, surface_format);

        let fade_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Post Fade Pipeline Layout"),
            bind_group_layouts: &[None, None, None, Some(&post_layout)],
            immediate_size: 0,
        });
        let fade_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("fade"),
            layout: Some(&fade_pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("fs_vert"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fade"),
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

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Post Sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });

        let targets = Self::make_targets(device, &blur_layout, &bloom_layout, &sampler, size);

        Self {
            blur_layout,
            bloom_layout,
            sampler,
            fade_pipeline,
            bright_pipeline,
            downsample_pipeline,
            blur_h_pipeline,
            blur_v_pipeline,
            composite_pipeline,
            post_buffer,
            post_bg,
            params,
            targets,
        }
    }

    pub fn set_params(
        &mut self,
        queue: &wgpu::Queue,
        bloom: f32,
        trail_persistence: f32,
        exposure: f32,
    ) {
        self.params[0] = bloom;
        self.params[1] = trail_persistence;
        self.params[2] = exposure;
        queue.write_buffer(&self.post_buffer, 0, bytemuck::cast_slice(&self.params));
    }

    pub fn set_time(&mut self, queue: &wgpu::Queue, time: f32) {
        self.params[3] = time;
        queue.write_buffer(&self.post_buffer, 0, bytemuck::cast_slice(&self.params));
    }

    fn make_targets(
        device: &wgpu::Device,
        blur_layout: &wgpu::BindGroupLayout,
        bloom_layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        size: (u32, u32),
    ) -> Targets {
        let target = |w: u32, h: u32, label: &str| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width: w.max(1),
                        height: h.max(1),
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: HDR_FORMAT,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        };

        let scene_view = target(size.0, size.1, "Scene HDR");
        let bloom_half_view = target(size.0 / 2, size.1 / 2, "Bloom Half");
        let bloom_q_a_view = target(size.0 / 4, size.1 / 4, "Bloom Quarter A");
        let bloom_q_b_view = target(size.0 / 4, size.1 / 4, "Bloom Quarter B");
        let bloom_eighth_view = target(size.0 / 8, size.1 / 8, "Bloom Eighth");

        let blur_bg = |view: &wgpu::TextureView, label: &str| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: blur_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(sampler),
                    },
                ],
            })
        };

        let bloom_pyramid_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Bloom Pyramid BG"),
            layout: bloom_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&bloom_half_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&bloom_q_a_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&bloom_eighth_view),
                },
            ],
        });

        Targets {
            scene_bg: blur_bg(&scene_view, "Scene BG"),
            bloom_half_bg: blur_bg(&bloom_half_view, "Bloom Half BG"),
            bloom_q_a_bg: blur_bg(&bloom_q_a_view, "Bloom Quarter A BG"),
            bloom_q_b_bg: blur_bg(&bloom_q_b_view, "Bloom Quarter B BG"),
            bloom_pyramid_bg,
            scene_view,
            bloom_half_view,
            bloom_q_a_view,
            bloom_q_b_view,
            bloom_eighth_view,
        }
    }

    pub fn resize(&mut self, device: &wgpu::Device, size: (u32, u32)) {
        self.targets = Self::make_targets(
            device,
            &self.blur_layout,
            &self.bloom_layout,
            &self.sampler,
            size,
        );
    }

    pub fn scene_view(&self) -> &wgpu::TextureView {
        &self.targets.scene_view
    }

    pub fn fade_scene(&self, encoder: &mut wgpu::CommandEncoder) {
        let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Trail Fade"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.targets.scene_view,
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
            multiview_mask: None,
        });
        rp.set_pipeline(&self.fade_pipeline);
        rp.set_bind_group(3, &self.post_bg, &[]);
        rp.draw(0..3, 0..1);
    }

    /// Run 3-tier Karis/tent/Gaussian bloom + AgX composite into `output`.
    pub fn run(&self, encoder: &mut wgpu::CommandEncoder, output: &wgpu::TextureView) {
        // Full -> 1/2 Karis soft-knee bright pass
        self.pass(
            encoder,
            &self.targets.bloom_half_view,
            &self.bright_pipeline,
            &self.targets.scene_bg,
            None,
            None,
            "Bloom Bright",
        );
        // 1/2 -> 1/4 radial tent downsample
        self.pass(
            encoder,
            &self.targets.bloom_q_a_view,
            &self.downsample_pipeline,
            &self.targets.bloom_half_bg,
            None,
            None,
            "Bloom Downsample 1/4",
        );
        // 1/4 separable Gaussian blur (H, V)
        self.pass(
            encoder,
            &self.targets.bloom_q_b_view,
            &self.blur_h_pipeline,
            &self.targets.bloom_q_a_bg,
            None,
            None,
            "Bloom Blur H",
        );
        self.pass(
            encoder,
            &self.targets.bloom_q_a_view,
            &self.blur_v_pipeline,
            &self.targets.bloom_q_b_bg,
            None,
            None,
            "Bloom Blur V",
        );
        // 1/4 -> 1/8 wide airy tent downsample
        self.pass(
            encoder,
            &self.targets.bloom_eighth_view,
            &self.downsample_pipeline,
            &self.targets.bloom_q_a_bg,
            None,
            None,
            "Bloom Downsample 1/8",
        );
        // Multi-scale combine + abyssal backdrop + AgX filmic tonemap
        self.pass(
            encoder,
            output,
            &self.composite_pipeline,
            &self.targets.scene_bg,
            Some(&self.targets.bloom_pyramid_bg),
            Some(&self.post_bg),
            "Composite",
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        pipeline: &wgpu::RenderPipeline,
        bind0: &wgpu::BindGroup,
        bind1: Option<&wgpu::BindGroup>,
        post: Option<&wgpu::BindGroup>,
        label: &str,
    ) {
        let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(label),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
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
        rp.set_pipeline(pipeline);
        rp.set_bind_group(0, bind0, &[]);
        if let Some(b1) = bind1 {
            rp.set_bind_group(1, b1, &[]);
        }
        if let Some(p) = post {
            rp.set_bind_group(3, p, &[]);
        }
        rp.draw(0..3, 0..1);
    }
}
