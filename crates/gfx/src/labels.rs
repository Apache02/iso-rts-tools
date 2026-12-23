//! Text labels on the map, kept on the GPU: a pixel font in an atlas made once, and one quad per
//! character of every label in an instance buffer made once, so a frame only moves them. Glyphs
//! are white with a black outline, one font pixel to a world pixel.

use bytemuck::{Pod, Zeroable};

use crate::DEPTH_FORMAT;
use crate::terrain::snap_pan;

/// Height of every glyph of the pixel font, in pixels.
pub const PIXEL_FONT_HEIGHT: u32 = 5;

/// Empty pixels between a glyph and the next.
const GLYPH_SPACING: u32 = 1;

/// The pixel font: each character with its rows, `#` lit. Digits are 3 × 5.
#[rustfmt::skip]
const PIXEL_FONT: [(char, [&str; PIXEL_FONT_HEIGHT as usize]); 12] = [
    ('0', ["###", "# #", "# #", "# #", "###"]),
    ('1', [" # ", "## ", " # ", " # ", "###"]),
    ('2', ["###", "  #", "###", "#  ", "###"]),
    ('3', ["###", "  #", "###", "  #", "###"]),
    ('4', ["# #", "# #", "###", "  #", "  #"]),
    ('5', ["###", "#  ", "###", "  #", "###"]),
    ('6', ["###", "#  ", "###", "# #", "###"]),
    ('7', ["###", "  #", "  #", " # ", " # "]),
    ('8', ["###", "# #", "###", "# #", "###"]),
    ('9', ["###", "# #", "###", "  #", "###"]),
    (',', ["  ", "  ", "  ", " #", "# "]),
    ('-', ["   ", "   ", "###", "   ", "   "]),
];

/// One character in the atlas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glyph {
    pub character: char,
    /// Left, top, width and height in atlas pixels.
    pub rect: [u32; 4],
}

/// The glyphs of the pixel font, each pixel 255 where lit and 0 elsewhere.
#[derive(Debug, Clone)]
pub struct GlyphAtlas {
    /// Width and height in pixels.
    pub size: [u32; 2],
    /// Coverage per pixel, row by row.
    pub pixels: Vec<u8>,
    pub glyphs: Vec<Glyph>,
}

impl GlyphAtlas {
    /// The pixel font: the digits, `,` and `-`, in one row with a pixel between.
    pub fn pixel_font() -> GlyphAtlas {
        let width: u32 = PIXEL_FONT
            .iter()
            .map(|(_, rows)| rows[0].len() as u32 + GLYPH_SPACING)
            .sum();
        let mut pixels = vec![0u8; (width * PIXEL_FONT_HEIGHT) as usize];
        let mut glyphs = Vec::new();
        let mut left = 0;
        for (character, rows) in PIXEL_FONT {
            let glyph_width = rows[0].len() as u32;
            for (y, row) in rows.iter().enumerate() {
                for (x, lit) in row.chars().enumerate() {
                    if lit == '#' {
                        pixels[y * width as usize + left as usize + x] = u8::MAX;
                    }
                }
            }
            glyphs.push(Glyph {
                character,
                rect: [left, 0, glyph_width, PIXEL_FONT_HEIGHT],
            });
            left += glyph_width + GLYPH_SPACING;
        }
        GlyphAtlas {
            size: [width, PIXEL_FONT_HEIGHT],
            pixels,
            glyphs,
        }
    }

    pub fn glyph(&self, character: char) -> Option<&Glyph> {
        self.glyphs.iter().find(|g| g.character == character)
    }
}

/// A text placed on the map, centred on `centre` (world pixels).
#[derive(Debug, Clone, PartialEq)]
pub struct Label {
    pub centre: [f32; 2],
    pub text: String,
}

/// One character of a label: its quad in world pixels and its rectangle in the atlas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlyphQuad {
    pub corner: [f32; 2],
    pub size: [f32; 2],
    /// Left, top, width and height in atlas pixels.
    pub rect: [u32; 4],
}

/// The quads of `label`, one font pixel to a world pixel, centred on its point and placed on
/// whole pixels so every font pixel stays square; characters the atlas lacks are left out.
pub fn layout(atlas: &GlyphAtlas, label: &Label) -> Vec<GlyphQuad> {
    let glyphs: Vec<&Glyph> = label.text.chars().filter_map(|c| atlas.glyph(c)).collect();
    let width: u32 = glyphs
        .iter()
        .map(|g| g.rect[2] + GLYPH_SPACING)
        .sum::<u32>();
    let width = width.saturating_sub(GLYPH_SPACING) as f32;
    let mut pen = (label.centre[0] - width / 2.0).floor();
    let top = (label.centre[1] - PIXEL_FONT_HEIGHT as f32 / 2.0).floor();
    glyphs
        .into_iter()
        .map(|glyph| {
            let [_, _, w, h] = glyph.rect;
            let quad = GlyphQuad {
                corner: [pen, top],
                size: [w as f32, h as f32],
                rect: glyph.rect,
            };
            pen += (w + GLYPH_SPACING) as f32;
            quad
        })
        .collect()
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Instance {
    corner: [f32; 2],
    /// Left, top, width and height in atlas pixels.
    rect: [u32; 4],
}

/// Draws labels into a render pass that has a colour and a depth attachment, over whatever is
/// there, ignoring depth.
pub struct LabelRenderer {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    uniforms: wgpu::Buffer,
    bind_group: Option<wgpu::BindGroup>,
    instances: Option<(wgpu::Buffer, u32)>,
}

impl LabelRenderer {
    pub fn new(device: &wgpu::Device, color_format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("labels.wgsl"));
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("labels"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("labels"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("labels"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Instance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Uint32x4],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: color_format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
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
            label: Some("labels view"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        LabelRenderer {
            pipeline,
            layout,
            uniforms,
            bind_group: None,
            instances: None,
        }
    }

    /// Uploads the glyphs.
    pub fn set_atlas(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, atlas: &GlyphAtlas) {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("label glyphs"),
            size: wgpu::Extent3d {
                width: atlas.size[0],
                height: atlas.size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            texture.as_image_copy(),
            &atlas.pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(atlas.size[0]),
                rows_per_image: None,
            },
            wgpu::Extent3d {
                width: atlas.size[0],
                height: atlas.size[1],
                depth_or_array_layers: 1,
            },
        );
        let view = texture.create_view(&Default::default());
        self.bind_group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("labels"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniforms.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
            ],
        }));
    }

    /// Lays out `labels` with `atlas` (the one given to [`LabelRenderer::set_atlas`]), one font
    /// pixel to a world pixel, and uploads their characters.
    pub fn set_labels(&mut self, device: &wgpu::Device, atlas: &GlyphAtlas, labels: &[Label]) {
        let instances: Vec<Instance> = labels
            .iter()
            .flat_map(|label| layout(atlas, label))
            .map(|quad| Instance {
                corner: quad.corner,
                rect: quad.rect,
            })
            .collect();
        if instances.is_empty() {
            self.instances = None;
            return;
        }
        let buffer = wgpu::util::DeviceExt::create_buffer_init(
            device,
            &wgpu::util::BufferInitDescriptor {
                label: Some("label characters"),
                contents: bytemuck::cast_slice(&instances),
                usage: wgpu::BufferUsages::VERTEX,
            },
        );
        self.instances = Some((buffer, instances.len() as u32));
    }

    /// Draws the labels; `pan` moves the world origin from the viewport centre, in pixels, as
    /// for the terrain.
    pub fn draw(
        &self,
        queue: &wgpu::Queue,
        pass: &mut wgpu::RenderPass<'_>,
        viewport: [u32; 2],
        pan: [f32; 2],
    ) {
        let (Some(bind_group), Some((instances, count))) = (&self.bind_group, &self.instances)
        else {
            return;
        };
        let [width, height] = viewport.map(|v| v.max(1) as f32);
        let pan = snap_pan(viewport, pan);
        queue.write_buffer(
            &self.uniforms,
            0,
            bytemuck::cast_slice(&[width, height, pan[0], pan[1]]),
        );
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, bind_group, &[]);
        pass.set_vertex_buffer(0, instances.slice(..));
        pass.draw(0..6, 0..*count);
    }
}
