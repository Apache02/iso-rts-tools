//! Draws baked voxel frames and the ground grid with wgpu.

pub mod border;
pub mod labels;
pub mod shrink;
pub mod sprites;
pub mod terrain;

use bytemuck::{Pod, Zeroable};
use voxel_bake::{Frame, View, project};

pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
pub const DEPTH_RANGE: f32 = 2048.0;

const BACKGROUND: wgpu::Color = wgpu::Color {
    r: 0x3a as f64 / 255.0,
    g: 0x3f as f64 / 255.0,
    b: 0x44 as f64 / 255.0,
    a: 1.0,
};
const GRID_HALF_CELLS: i32 = 8;
const GRID_VERTICES: u64 = (GRID_HALF_CELLS as u64 * 2 + 1) * 4;

pub fn depth_to_ndc(view_z: f32) -> f32 {
    (0.5 + view_z / (2.0 * DEPTH_RANGE)).clamp(0.0, 1.0)
}

pub struct Scene {
    pub view: View,
    pub pan: [f32; 2],
    pub viewport: [u32; 2],
    pub cell_size: u32,
    pub light_dir: [f32; 3],
    pub team_color: Option<[u8; 3]>,
    pub remap: (u8, u8),
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniforms {
    viewport_origin: [f32; 4],
    size_range: [f32; 4],
    team: [f32; 4],
    light: [f32; 4],
    remap: [u32; 4],
}

struct FrameTextures {
    size: (u32, u32),
    color: wgpu::Texture,
    normal: wgpu::Texture,
    depth: wgpu::Texture,
    bind_group: wgpu::BindGroup,
}

struct CurrentFrame {
    origin: [i32; 2],
}

pub struct Renderer {
    sprite_pipeline: wgpu::RenderPipeline,
    grid_pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    uniforms: wgpu::Buffer,
    grid: wgpu::Buffer,
    palette: wgpu::Texture,
    palette_view: wgpu::TextureView,
    textures: Option<FrameTextures>,
    current: Option<CurrentFrame>,
    max_texture_size: u32,
}

fn texture_entry(binding: u32, sample_type: wgpu::TextureSampleType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn depth_state(format: wgpu::TextureFormat) -> wgpu::DepthStencilState {
    wgpu::DepthStencilState {
        format,
        depth_write_enabled: Some(true),
        depth_compare: Some(wgpu::CompareFunction::Less),
        stencil: wgpu::StencilState::default(),
        bias: wgpu::DepthBiasState::default(),
    }
}

fn create_texture(
    device: &wgpu::Device,
    size: (u32, u32),
    format: wgpu::TextureFormat,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: size.0,
            height: size.1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

fn write_texture(queue: &wgpu::Queue, texture: &wgpu::Texture, bytes: &[u8], bytes_per_pixel: u32) {
    let size = texture.size();
    queue.write_texture(
        texture.as_image_copy(),
        bytes,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(size.width * bytes_per_pixel),
            rows_per_image: None,
        },
        size,
    );
}

impl Renderer {
    pub fn new(device: &wgpu::Device, color_format: wgpu::TextureFormat) -> Self {
        let float = wgpu::TextureSampleType::Float { filterable: false };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sprite"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                texture_entry(1, wgpu::TextureSampleType::Uint),
                texture_entry(2, float),
                texture_entry(3, float),
                texture_entry(4, float),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sprite"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let sprite_shader = device.create_shader_module(wgpu::include_wgsl!("sprite.wgsl"));
        let grid_shader = device.create_shader_module(wgpu::include_wgsl!("grid.wgsl"));
        let target = [Some(wgpu::ColorTargetState {
            format: color_format,
            blend: None,
            write_mask: wgpu::ColorWrites::ALL,
        })];

        let sprite_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sprite"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &sprite_shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: Some(depth_state(DEPTH_FORMAT)),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &sprite_shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &target,
            }),
            multiview_mask: None,
            cache: None,
        });
        let grid_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("grid"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &grid_shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 12,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3],
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::LineList,
                ..Default::default()
            },
            depth_stencil: Some(depth_state(DEPTH_FORMAT)),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &grid_shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &target,
            }),
            multiview_mask: None,
            cache: None,
        });

        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sprite uniforms"),
            size: size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let grid = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("grid"),
            size: GRID_VERTICES * 12,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let palette = create_texture(device, (256, 1), wgpu::TextureFormat::Rgba8Unorm);
        let palette_view = palette.create_view(&Default::default());

        Self {
            sprite_pipeline,
            grid_pipeline,
            layout,
            uniforms,
            grid,
            palette,
            palette_view,
            textures: None,
            current: None,
            max_texture_size: device.limits().max_texture_dimension_2d,
        }
    }

    pub fn set_palette(&mut self, queue: &wgpu::Queue, palette: &palette::Palette) {
        let rgba: Vec<u8> = palette
            .iter()
            .flat_map(|[r, g, b]| [*r, *g, *b, 255])
            .collect();
        write_texture(queue, &self.palette, &rgba, 4);
    }

    pub fn set_frame(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, frame: &Frame) {
        let size = (frame.width, frame.height);
        if size.0 == 0 || size.1 == 0 || size.0.max(size.1) > self.max_texture_size {
            self.current = None;
            return;
        }
        if self.textures.as_ref().is_none_or(|t| t.size != size) {
            self.textures = Some(self.create_frame_textures(device, size));
        }
        let Some(textures) = &self.textures else {
            return;
        };
        let normal: Vec<u8> = frame
            .normal
            .iter()
            .flat_map(|[x, y, z]| [*x, *y, *z, 255])
            .collect();
        write_texture(queue, &textures.color, &frame.color, 1);
        write_texture(queue, &textures.normal, &normal, 4);
        write_texture(
            queue,
            &textures.depth,
            bytemuck::cast_slice(&frame.depth),
            4,
        );
        self.current = Some(CurrentFrame {
            origin: frame.origin,
        });
    }

    fn create_frame_textures(&self, device: &wgpu::Device, size: (u32, u32)) -> FrameTextures {
        let color = create_texture(device, size, wgpu::TextureFormat::R8Uint);
        let normal = create_texture(device, size, wgpu::TextureFormat::Rgba8Unorm);
        let depth = create_texture(device, size, wgpu::TextureFormat::R32Float);
        let color_view = color.create_view(&Default::default());
        let normal_view = normal.create_view(&Default::default());
        let depth_view = depth.create_view(&Default::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sprite"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniforms.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&color_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&normal_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&depth_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&self.palette_view),
                },
            ],
        });
        FrameTextures {
            size,
            color,
            normal,
            depth,
            bind_group,
        }
    }

    fn write_grid(&self, queue: &wgpu::Queue, scene: &Scene) {
        let [width, height] = scene.viewport.map(|v| v.max(1) as f32);
        let ppv = scene.view.pixels_per_voxel as f32;
        let vertex = |x: f32, y: f32| {
            let [sx, sy, view_z] = project([x, y, 0.0], scene.view.yaw, scene.view.pitch);
            let px = width / 2.0 + scene.pan[0] + sx * ppv;
            let py = height / 2.0 + scene.pan[1] + sy * ppv;
            [
                px / width * 2.0 - 1.0,
                1.0 - py / height * 2.0,
                depth_to_ndc(view_z),
            ]
        };
        let cell = scene.cell_size.max(1) as f32;
        let edge = GRID_HALF_CELLS as f32 * cell;
        let mut vertices = Vec::with_capacity(GRID_VERTICES as usize);
        for line in -GRID_HALF_CELLS..=GRID_HALF_CELLS {
            let at = line as f32 * cell;
            vertices.extend([vertex(at, -edge), vertex(at, edge)]);
            vertices.extend([vertex(-edge, at), vertex(edge, at)]);
        }
        queue.write_buffer(&self.grid, 0, bytemuck::cast_slice(&vertices));
    }

    pub fn draw(
        &mut self,
        _device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        color: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        scene: &Scene,
    ) {
        self.write_grid(queue, scene);
        let sprite = self.current.as_ref().zip(self.textures.as_ref());
        if let Some((current, textures)) = sprite {
            queue.write_buffer(
                &self.uniforms,
                0,
                bytemuck::bytes_of(&sprite_uniforms(scene, current.origin, textures.size)),
            );
        }

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("scene"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(BACKGROUND),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.grid_pipeline);
        pass.set_vertex_buffer(0, self.grid.slice(..));
        pass.draw(0..GRID_VERTICES as u32, 0..1);
        if let Some((_, textures)) = sprite {
            pass.set_pipeline(&self.sprite_pipeline);
            pass.set_bind_group(0, &textures.bind_group, &[]);
            pass.draw(0..4, 0..1);
        }
    }
}

fn sprite_uniforms(scene: &Scene, origin: [i32; 2], size: (u32, u32)) -> Uniforms {
    let [width, height] = scene.viewport.map(|v| v.max(1) as f32);
    let left = (width / 2.0 + scene.pan[0] - origin[0] as f32).floor();
    let top = (height / 2.0 + scene.pan[1] - origin[1] as f32).floor();
    let team = scene.team_color.map_or([0.0; 4], |[r, g, b]| {
        [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0]
    });
    let [lx, ly, lz] = scene.light_dir;
    Uniforms {
        viewport_origin: [width, height, left, top],
        size_range: [size.0 as f32, size.1 as f32, DEPTH_RANGE, 0.0],
        team,
        light: [lx, ly, lz, 0.0],
        remap: [scene.remap.0 as u32, scene.remap.1 as u32, 0, 0],
    }
}
