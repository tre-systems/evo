//! HDR scene target + half-res backdrop + ping-pong world-reprojected half-res wake trails +
//! 3-tier multi-scale bloom + AgX Punchy filmic post-processing.

use wgpu::util::DeviceExt;

pub const HDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

struct Targets {
    scene_view: wgpu::TextureView,
    backdrop_view: wgpu::TextureView,
    backdrop_bg: wgpu::BindGroup,
    trail_a_view: wgpu::TextureView,
    trail_b_view: wgpu::TextureView,
    bloom_half_view: wgpu::TextureView,
    bloom_half_b_view: wgpu::TextureView,
    bloom_q_a_view: wgpu::TextureView,
    bloom_q_b_view: wgpu::TextureView,
    bloom_eighth_view: wgpu::TextureView,
    scene_bg: wgpu::BindGroup,
    trail_a_bg: wgpu::BindGroup,
    trail_b_bg: wgpu::BindGroup,
    bloom_half_bg: wgpu::BindGroup,
    bloom_half_b_bg: wgpu::BindGroup,
    bloom_q_a_bg: wgpu::BindGroup,
    bloom_q_b_bg: wgpu::BindGroup,
    bloom_pyramid_bg: wgpu::BindGroup,
}

pub struct PostProcess {
    blur_layout: wgpu::BindGroupLayout,
    bloom_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    fade_trails_pipeline: wgpu::RenderPipeline,
    composite_trails_pipeline: wgpu::RenderPipeline,
    enlarge_backdrop_pipeline: wgpu::RenderPipeline,
    bright_pipeline: wgpu::RenderPipeline,
    downsample_pipeline: wgpu::RenderPipeline,
    blur_h_pipeline: wgpu::RenderPipeline,
    blur_v_pipeline: wgpu::RenderPipeline,
    composite_pipeline: wgpu::RenderPipeline,
    post_buffer: wgpu::Buffer,
    post_bg: wgpu::BindGroup,
    params: [f32; 8],
    targets: Targets,
    trail_flip: bool,
    needs_clear: bool,
    prev_cam: Option<(f32, f32, f32)>, // (zoom, x, y)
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

        // group 0: primary texture + linear sampler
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

        // group 1: post params uniform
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

        // group 2: 3-tier bloom pyramid textures (composite pass only)
        let bloom_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Post Bloom Pyramid Layout"),
            entries: &[tex_entry(0), tex_entry(1), tex_entry(2)],
        });

        let encode_srgb = if surface_format.is_srgb() { 0.0 } else { 1.0 };
        let params = [0.40f32, 0.87, 0.92, 0.0, encode_srgb, 1.0, 0.0, 0.0];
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

        // Contiguous bind group layouts with zero `None` gaps.
        let blur_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Post Blur Pipeline Layout"),
            bind_group_layouts: &[Some(&blur_layout)],
            immediate_size: 0,
        });
        let fade_trails_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Post Fade Trails Pipeline Layout"),
            bind_group_layouts: &[Some(&blur_layout), Some(&post_layout)],
            immediate_size: 0,
        });
        let composite_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Post Composite Pipeline Layout"),
            bind_group_layouts: &[Some(&blur_layout), Some(&post_layout), Some(&bloom_layout)],
            immediate_size: 0,
        });

        let pipeline = |entry: &str,
                        layout: &wgpu::PipelineLayout,
                        format: wgpu::TextureFormat,
                        blend: Option<wgpu::BlendState>| {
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

        let additive = Some(wgpu::BlendState {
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

        let fade_trails_pipeline = pipeline("fade_trails", &fade_trails_pl, HDR_FORMAT, None);
        let composite_trails_pipeline =
            pipeline("composite_trails", &blur_pl, HDR_FORMAT, additive);
        let enlarge_backdrop_pipeline = pipeline("enlarge_backdrop", &blur_pl, HDR_FORMAT, None);
        let bright_pipeline = pipeline("bright_pass", &blur_pl, HDR_FORMAT, None);
        let downsample_pipeline = pipeline("downsample", &blur_pl, HDR_FORMAT, None);
        let blur_h_pipeline = pipeline("blur_h", &blur_pl, HDR_FORMAT, None);
        let blur_v_pipeline = pipeline("blur_v", &blur_pl, HDR_FORMAT, None);
        let composite_pipeline = pipeline("composite", &composite_pl, surface_format, None);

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
            fade_trails_pipeline,
            composite_trails_pipeline,
            enlarge_backdrop_pipeline,
            bright_pipeline,
            downsample_pipeline,
            blur_h_pipeline,
            blur_v_pipeline,
            composite_pipeline,
            post_buffer,
            post_bg,
            params,
            targets,
            trail_flip: false,
            needs_clear: true,
            prev_cam: None,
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

    /// Update time and camera-reprojection deltas for world-anchored wake trails.
    pub fn set_frame_state(
        &mut self,
        queue: &wgpu::Queue,
        time: f32,
        cam_zoom: f32,
        cam_x: f32,
        cam_y: f32,
        aspect: f32,
    ) {
        let a = aspect.max(0.001);
        let ascale_x = 1.0f32.min(1.0 / a);
        let ascale_y = 1.0f32.min(a);

        let (zoom_ratio, shift_x, shift_y) = if let Some((pz, px, py)) = self.prev_cam {
            let zr = pz / cam_zoom.max(1e-4);
            let sx = (px - cam_x) * pz * ascale_x;
            let sy = (py - cam_y) * pz * ascale_y;
            (zr, sx, sy)
        } else {
            (1.0, 0.0, 0.0)
        };
        self.prev_cam = Some((cam_zoom, cam_x, cam_y));

        self.params[3] = time;
        self.params[5] = zoom_ratio;
        self.params[6] = shift_x;
        self.params[7] = shift_y;
        queue.write_buffer(&self.post_buffer, 0, bytemuck::cast_slice(&self.params));
    }

    /// Clear camera memory and flag both ping-pong trail textures for GPU clear
    /// on the next `advance_trails` pass (e.g. on reset/world switch).
    pub fn reset_trails(&mut self) {
        self.prev_cam = None;
        self.needs_clear = true;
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
        let backdrop_view = target(size.0.div_ceil(2), size.1.div_ceil(2), "Backdrop HDR");
        let trail_a_view = target(size.0 / 2, size.1 / 2, "Trail HDR A");
        let trail_b_view = target(size.0 / 2, size.1 / 2, "Trail HDR B");
        let bloom_half_view = target(size.0 / 2, size.1 / 2, "Bloom Half A");
        let bloom_half_b_view = target(size.0 / 2, size.1 / 2, "Bloom Half B");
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
            backdrop_bg: blur_bg(&backdrop_view, "Backdrop BG"),
            backdrop_view,
            trail_a_bg: blur_bg(&trail_a_view, "Trail A BG"),
            trail_b_bg: blur_bg(&trail_b_view, "Trail B BG"),
            bloom_half_bg: blur_bg(&bloom_half_view, "Bloom Half A BG"),
            bloom_half_b_bg: blur_bg(&bloom_half_b_view, "Bloom Half B BG"),
            bloom_q_a_bg: blur_bg(&bloom_q_a_view, "Bloom Quarter A BG"),
            bloom_q_b_bg: blur_bg(&bloom_q_b_view, "Bloom Quarter B BG"),
            bloom_pyramid_bg,
            scene_view,
            trail_a_view,
            trail_b_view,
            bloom_half_view,
            bloom_half_b_view,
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
        self.prev_cam = None;
        self.needs_clear = true;
    }

    pub fn scene_view(&self) -> &wgpu::TextureView {
        &self.targets.scene_view
    }

    /// Half-resolution target for the backdrop.
    pub fn backdrop_view(&self) -> &wgpu::TextureView {
        &self.targets.backdrop_view
    }

    /// Enlarge the backdrop to fill the active scene pass.
    pub fn draw_backdrop_into_scene<'a>(&'a self, render_pass: &mut wgpu::RenderPass<'a>) {
        render_pass.set_pipeline(&self.enlarge_backdrop_pipeline);
        render_pass.set_bind_group(0, &self.targets.backdrop_bg, &[]);
        render_pass.draw(0..3, 0..1);
    }

    /// Current destination wake-trail view (after `advance_trails` flips).
    pub fn trail_dst_view(&self) -> &wgpu::TextureView {
        if self.trail_flip {
            &self.targets.trail_b_view
        } else {
            &self.targets.trail_a_view
        }
    }

    /// Clear both ping-pong trail targets when flagged, or reproject & decay
    /// the previous frame's wake buffer into the new target.
    pub fn advance_trails(&mut self, encoder: &mut wgpu::CommandEncoder) {
        self.trail_flip = !self.trail_flip;
        if self.needs_clear {
            self.needs_clear = false;
            for (view, label) in [
                (&self.targets.trail_a_view, "Clear Trail A"),
                (&self.targets.trail_b_view, "Clear Trail B"),
            ] {
                let _rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some(label),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view,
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
            }
            return;
        }
        let (src_bg, dst_view) = if self.trail_flip {
            (&self.targets.trail_a_bg, &self.targets.trail_b_view)
        } else {
            (&self.targets.trail_b_bg, &self.targets.trail_a_view)
        };
        self.pass(
            encoder,
            dst_view,
            &self.fade_trails_pipeline,
            src_bg,
            Some(&self.post_bg),
            None,
            "Reproject Wake Trails",
        );
    }

    /// Draw the current wake trail layer additively into the active scene pass.
    pub fn draw_trails_into_scene<'a>(&'a self, render_pass: &mut wgpu::RenderPass<'a>) {
        let src_bg = if self.trail_flip {
            &self.targets.trail_b_bg
        } else {
            &self.targets.trail_a_bg
        };
        render_pass.set_pipeline(&self.composite_trails_pipeline);
        render_pass.set_bind_group(0, src_bg, &[]);
        render_pass.draw(0..3, 0..1);
    }

    /// Run 3-tier Karis/tent/Gaussian bloom (including blurred 1/2 tier) + AgX composite into `output`.
    pub fn run(&self, encoder: &mut wgpu::CommandEncoder, output: &wgpu::TextureView) {
        self.pass(
            encoder,
            &self.targets.bloom_half_view,
            &self.bright_pipeline,
            &self.targets.scene_bg,
            None,
            None,
            "Bloom Bright",
        );
        self.pass(
            encoder,
            &self.targets.bloom_half_b_view,
            &self.blur_h_pipeline,
            &self.targets.bloom_half_bg,
            None,
            None,
            "Bloom Half Blur H",
        );
        self.pass(
            encoder,
            &self.targets.bloom_half_view,
            &self.blur_v_pipeline,
            &self.targets.bloom_half_b_bg,
            None,
            None,
            "Bloom Half Blur V",
        );
        self.pass(
            encoder,
            &self.targets.bloom_q_a_view,
            &self.downsample_pipeline,
            &self.targets.bloom_half_bg,
            None,
            None,
            "Bloom Downsample 1/4",
        );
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
        self.pass(
            encoder,
            &self.targets.bloom_eighth_view,
            &self.downsample_pipeline,
            &self.targets.bloom_q_a_bg,
            None,
            None,
            "Bloom Downsample 1/8",
        );
        self.pass(
            encoder,
            output,
            &self.composite_pipeline,
            &self.targets.scene_bg,
            Some(&self.post_bg),
            Some(&self.targets.bloom_pyramid_bg),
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
        post: Option<&wgpu::BindGroup>,
        bind2: Option<&wgpu::BindGroup>,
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
        if let Some(p) = post {
            rp.set_bind_group(1, p, &[]);
        }
        if let Some(b2) = bind2 {
            rp.set_bind_group(2, b2, &[]);
        }
        rp.draw(0..3, 0..1);
    }
}
