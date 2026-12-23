//! The border of a rectangle, equally wide however large the map is shown.

use bytemuck::{Pod, Zeroable};

use crate::DEPTH_FORMAT;

/// How wide the border is, in target pixels. It lies outside its rectangle.
pub const BORDER_WIDTH: u32 = 2;
pub const BORDER_COLOUR: [u8; 3] = [255, 0, 0];

/// Matches `Border` in `border.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniforms {
    inside: [f32; 4],
    colour: [f32; 4],
    size: [f32; 2],
    width: f32,
    padding: f32,
}

/// Draws one border into a render pass that has a colour and a depth attachment, over whatever
/// is there, ignoring depth.
pub struct BorderRenderer {
    pipeline: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

impl BorderRenderer {
    pub fn new(device: &wgpu::Device, color_format: wgpu::TextureFormat) -> BorderRenderer {
        let shader = device.create_shader_module(wgpu::include_wgsl!("border.wgsl"));
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("border"),
            layout: None,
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
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("border"),
            size: size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("border"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            }],
        });
        BorderRenderer {
            pipeline,
            uniforms,
            bind_group,
        }
    }

    /// Draws the border around the rectangle from `min` to `max`, in pixels of a target of
    /// `size`, which the pass's viewport must cover.
    pub fn draw(
        &self,
        queue: &wgpu::Queue,
        pass: &mut wgpu::RenderPass<'_>,
        size: [u32; 2],
        min: [f32; 2],
        max: [f32; 2],
    ) {
        // On whole pixels every side is equally wide.
        let [left, top, right, bottom] = [min[0], min[1], max[0], max[1]].map(f32::round);
        let [r, g, b] = BORDER_COLOUR.map(|v| f32::from(v) / 255.0);
        let uniforms = Uniforms {
            inside: [left, top, right, bottom],
            colour: [r, g, b, 1.0],
            size: size.map(|v| v.max(1) as f32),
            width: BORDER_WIDTH as f32,
            padding: 0.0,
        };
        queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&uniforms));
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.draw(0..6, 0..1);
    }
}
