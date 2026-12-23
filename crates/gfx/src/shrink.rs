//! Shows a scene smaller than it is drawn: it is drawn into a texture several times the window's
//! size, and every window pixel is the average of a square of the texture's. Drawing straight
//! into the window would show every second or fourth pixel of the pictures and drop the rest.

use crate::DEPTH_FORMAT;

/// The most pixels the texture may have; a larger scene is drawn with fewer samples.
const MAX_AREA: u64 = 1 << 24;

/// How many samples a side of a window pixel gets when `wanted` (a power of two) would be best:
/// halved until the texture is no larger than the card and the memory allow.
pub fn samples(window: [u32; 2], wanted: u32, max_side: u32) -> u32 {
    let fits = |samples: u32| {
        let [width, height] = window.map(|side| u64::from(side) * u64::from(samples));
        width.max(height) <= u64::from(max_side) && width * height <= MAX_AREA
    };
    let mut samples = wanted.max(1);
    while samples > 1 && !fits(samples) {
        samples /= 2;
    }
    samples
}

struct Target {
    window: [u32; 2],
    samples: u32,
    colour: wgpu::TextureView,
    depth: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
}

/// Holds the texture and draws it into the window.
pub struct Shrinker {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
    max_side: u32,
    target: Option<Target>,
}

impl Shrinker {
    pub fn new(device: &wgpu::Device, color_format: wgpu::TextureFormat) -> Shrinker {
        let shader = device.create_shader_module(wgpu::include_wgsl!("shrink.wgsl"));
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shrink"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shrink"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shrink"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(color_format.into())],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        Shrinker {
            pipeline,
            layout,
            format: color_format,
            max_side: device.limits().max_texture_dimension_2d,
            target: None,
        }
    }

    /// The colour and depth to draw a scene into that the window shows `times` (a power of two)
    /// smaller, and their size. They are kept while the window and `times` stay.
    pub fn target(
        &mut self,
        device: &wgpu::Device,
        window: [u32; 2],
        times: u32,
    ) -> (&wgpu::TextureView, &wgpu::TextureView, [u32; 2]) {
        let window = window.map(|side| side.max(1));
        let samples = samples(window, times, self.max_side);
        let kept = self
            .target
            .take()
            .filter(|target| (target.window, target.samples) == (window, samples));
        let target = kept.unwrap_or_else(|| self.create(device, window, samples));
        let target = self.target.insert(target);
        (
            &target.colour,
            &target.depth,
            window.map(|side| side * samples),
        )
    }

    /// Frees the texture until it is needed again.
    pub fn release(&mut self) {
        self.target = None;
    }

    fn create(&self, device: &wgpu::Device, window: [u32; 2], samples: u32) -> Target {
        let texture = |label, format, usage| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: window[0] * samples,
                    height: window[1] * samples,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | usage,
                view_formats: &[],
            });
            texture.create_view(&Default::default())
        };
        let colour = texture(
            "shrink colour",
            self.format,
            wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let depth = texture("shrink depth", DEPTH_FORMAT, wgpu::TextureUsages::empty());
        let uniforms = wgpu::util::DeviceExt::create_buffer_init(
            device,
            &wgpu::util::BufferInitDescriptor {
                label: Some("shrink"),
                contents: bytemuck::cast_slice(&[samples, 0, 0, 0]),
                usage: wgpu::BufferUsages::UNIFORM,
            },
        );
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shrink"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&colour),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: uniforms.as_entire_binding(),
                },
            ],
        });
        Target {
            window,
            samples,
            colour,
            depth,
            bind_group,
        }
    }

    /// Draws what is in the texture over the whole of a pass that has a colour and a depth
    /// attachment.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        let Some(target) = &self.target else {
            return;
        };
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &target.bind_group, &[]);
        pass.draw(0..3, 0..1);
    }
}
