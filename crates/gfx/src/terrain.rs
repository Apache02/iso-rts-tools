//! Draws map terrain: each cell's tile picture from a palette atlas, or a flat coloured diamond,
//! with optional outlines. Terrain writes the depth of the ground each pixel shows, for units
//! drawn later.

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::DEPTH_FORMAT;

pub mod atlas;

use atlas::{AtlasFull, pack_growing};

/// Width of a cell's diamond in pixels.
pub const CELL_WIDTH: i32 = 60;
/// Height of a cell's diamond in pixels.
pub const CELL_HEIGHT: i32 = 30;
/// How many pixels one height level raises a cell.
pub const LEVEL_HEIGHT: i32 = 15;
/// Colour of a cell whose tile picture is missing; the same grey as `mapfile::FALLBACK_COLOUR`.
pub const MISSING_COLOUR: [u8; 3] = [110, 110, 110];
/// Ground rows map into the depth range over this many pixels each way from row 0; keep in step
/// with `GROUND_RANGE` in `terrain.wgsl`.
pub const GROUND_RANGE: f32 = 32768.0;
/// Outline colour as a fraction of the cell's colour.
const GRID_DARKEN: f32 = 0.75;
/// Colour of outlines around tile cells.
const TILE_OUTLINE: [u8; 4] = [0, 0, 0, u8::MAX];
const LINE_VERTICES_PER_CELL: usize = 8;
const PALETTE_SIZE: u32 = 256;
/// Vertex kinds, matched in `terrain.wgsl`.
const KIND_COLOUR: u32 = 0;
const KIND_TILE: u32 = 1;

/// A palette-indexed picture with a z value per pixel; index 0 is transparent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TilePicture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    /// How far each pixel's ground is above the bottom of the owning cell's diamond.
    pub z: Vec<u8>,
}

/// Index of a picture in the slice given to [`TerrainRenderer::set_tiles`].
pub type PictureId = u32;

/// What a cell shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellLook {
    /// A flat diamond of one colour.
    Colour([u8; 3]),
    /// A tile picture for the diamond; `extra` is drawn at `offset` pixels from the diamond's
    /// top-left corner.
    Tile {
        diamond: PictureId,
        extra: Option<(PictureId, [i32; 2])>,
    },
}

/// One terrain cell to draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerrainCell {
    pub x: i32,
    pub y: i32,
    pub level: i32,
    pub look: CellLook,
    /// A colour blended over the cell's diamond and extra by its alpha; [`NO_TINT`] for none.
    pub tint: [u8; 4],
}

/// A tint that leaves a cell as it is.
pub const NO_TINT: [u8; 4] = [0; 4];

/// The centre of a cell on screen, in pixels from the world origin.
pub fn cell_screen_center(x: i32, y: i32, level: i32) -> [i32; 2] {
    [
        (x - y) * CELL_WIDTH / 2,
        (x + y) * CELL_HEIGHT / 2 - level * LEVEL_HEIGHT,
    ]
}

/// The pan that puts the world origin on a whole pixel of a `viewport` (in pixels), so every
/// picture pixel covers exactly one screen pixel; at a half-pixel offset neighbouring tiles
/// would round apart and leave gaps. Everything drawn over the map uses the same pan.
pub fn snap_pan(viewport: [u32; 2], pan: [f32; 2]) -> [f32; 2] {
    let snap = |size: u32, pan: f32| {
        let half = size.max(1) as f32 / 2.0;
        (half + pan).round() - half
    };
    [snap(viewport[0], pan[0]), snap(viewport[1], pan[1])]
}

/// Depth written for a terrain pixel whose ground lies on screen row `ground_row` (world pixels)
/// once lowered to level 0, so raised ground counts as near as it lies: rows nearer the viewer
/// (larger) give smaller depths.
pub fn ground_depth(ground_row: f32) -> f32 {
    (0.5 - ground_row / (2.0 * GROUND_RANGE)).clamp(0.0, 1.0)
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vertex {
    /// World position in pixels.
    world: [f32; 2],
    /// Atlas pixel coordinate; unused for colour cells.
    texel: [f32; 2],
    colour: [u8; 4],
    /// Screen row of the bottom of the owning cell's diamond.
    bottom: f32,
    kind: u32,
    /// How many rows the owning cell is raised by its level; depth counts rows as at level 0.
    lift: f32,
    /// The owning cell's tint.
    tint: [u8; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LineVertex {
    world: [f32; 2],
    colour: [u8; 4],
}

struct Mesh {
    fill: wgpu::Buffer,
    fill_vertices: u32,
    lines: wgpu::Buffer,
    line_vertices: u32,
}

/// Where a picture lies in the atlas.
#[derive(Clone, Copy)]
struct Placement {
    corner: [u32; 2],
    size: [u32; 2],
}

/// Draws terrain cells into a render pass that has a colour and a depth attachment.
pub struct TerrainRenderer {
    fill_pipeline: wgpu::RenderPipeline,
    line_pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    uniforms: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    palette: wgpu::Texture,
    placements: Vec<Placement>,
    max_side: u32,
    mesh: Option<Mesh>,
}

fn texture(
    device: &wgpu::Device,
    label: &str,
    size: [u32; 2],
    format: wgpu::TextureFormat,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: size[0],
            height: size[1],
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

impl TerrainRenderer {
    pub fn new(device: &wgpu::Device, color_format: wgpu::TextureFormat) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("terrain"),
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
                texture_entry(1, wgpu::TextureSampleType::Uint),
                texture_entry(2, wgpu::TextureSampleType::Float { filterable: false }),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("terrain"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let shader = device.create_shader_module(wgpu::include_wgsl!("terrain.wgsl"));
        let target = [Some(wgpu::ColorTargetState {
            format: color_format,
            blend: None,
            write_mask: wgpu::ColorWrites::ALL,
        })];
        // Terrain keeps painter's order and writes the ground depth for later passes.
        let depth = |write: bool| wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(write),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        };
        let fill_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("terrain fill"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_fill"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x2, 1 => Float32x2, 2 => Unorm8x4, 3 => Float32, 4 => Uint32,
                        5 => Float32, 6 => Unorm8x4
                    ],
                })],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(depth(true)),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_fill"),
                compilation_options: Default::default(),
                targets: &target,
            }),
            multiview_mask: None,
            cache: None,
        });
        let line_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("terrain lines"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_line"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<LineVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Unorm8x4],
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::LineList,
                ..Default::default()
            },
            depth_stencil: Some(depth(false)),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_line"),
                compilation_options: Default::default(),
                targets: &target,
            }),
            multiview_mask: None,
            cache: None,
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("terrain view"),
            size: size_of::<[f32; 4]>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let palette = texture(
            device,
            "terrain palette",
            [PALETTE_SIZE, 1],
            wgpu::TextureFormat::Rgba8Unorm,
        );
        let atlas = texture(
            device,
            "terrain atlas",
            [1, 1],
            wgpu::TextureFormat::Rg8Uint,
        );
        let bind_group = Self::bind(device, &layout, &uniforms, &atlas, &palette);
        Self {
            fill_pipeline,
            line_pipeline,
            layout,
            uniforms,
            bind_group,
            palette,
            placements: Vec::new(),
            max_side: device.limits().max_texture_dimension_2d,
            mesh: None,
        }
    }

    fn bind(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        uniforms: &wgpu::Buffer,
        atlas: &wgpu::Texture,
        palette: &wgpu::Texture,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("terrain"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniforms.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(
                        &atlas.create_view(&Default::default()),
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(
                        &palette.create_view(&Default::default()),
                    ),
                },
            ],
        })
    }

    /// Uploads every picture into the atlas, and the palette; picture ids are indices into
    /// `pictures`. Replaces earlier pictures. Call before [`Self::set_cells`].
    pub fn set_tiles(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pictures: &[TilePicture],
        palette: &palette::Palette,
    ) -> Result<(), AtlasFull> {
        let sizes: Vec<[u32; 2]> = pictures.iter().map(|p| [p.width, p.height]).collect();
        let (side, corners) = pack_growing(&sizes, self.max_side)?;
        let mut texels = vec![0u8; (side * side * 2) as usize];
        for (picture, corner) in pictures.iter().zip(&corners) {
            for row in 0..picture.height {
                for column in 0..picture.width {
                    let source = (row * picture.width + column) as usize;
                    let target = ((corner[1] + row) * side + corner[0] + column) as usize * 2;
                    texels[target] = picture.pixels.get(source).copied().unwrap_or(0);
                    texels[target + 1] = picture.z.get(source).copied().unwrap_or(0);
                }
            }
        }
        let atlas = texture(
            device,
            "terrain atlas",
            [side, side],
            wgpu::TextureFormat::Rg8Uint,
        );
        queue.write_texture(
            atlas.as_image_copy(),
            &texels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(side * 2),
                rows_per_image: None,
            },
            atlas.size(),
        );
        let rgba: Vec<u8> = palette
            .iter()
            .flat_map(|&[r, g, b]| [r, g, b, u8::MAX])
            .collect();
        queue.write_texture(
            self.palette.as_image_copy(),
            &rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(PALETTE_SIZE * 4),
                rows_per_image: None,
            },
            self.palette.size(),
        );
        self.bind_group = Self::bind(device, &self.layout, &self.uniforms, &atlas, &self.palette);
        self.placements = corners
            .into_iter()
            .zip(sizes)
            .map(|(corner, size)| Placement { corner, size })
            .collect();
        Ok(())
    }

    /// Replaces the cells to draw, back to front by `(x + y, x)`, each cell's extra right after
    /// its diamond: an extra (a cliff face, a bridge support) covers the cells behind it, and the
    /// nearer cells cover it.
    pub fn set_cells(&mut self, device: &wgpu::Device, cells: &[TerrainCell]) {
        if cells.is_empty() {
            self.mesh = None;
            return;
        }
        let mut sorted = cells.to_vec();
        sorted.sort_by_key(|c| (c.x + c.y, c.x));
        let mut fill = Vec::new();
        let mut lines = Vec::with_capacity(sorted.len() * LINE_VERTICES_PER_CELL);
        for cell in &sorted {
            let [cx, cy] = cell_screen_center(cell.x, cell.y, cell.level).map(|v| v as f32);
            let (half_w, half_h) = ((CELL_WIDTH / 2) as f32, (CELL_HEIGHT / 2) as f32);
            let bottom = cy + half_h;
            let lift = (cell.level * LEVEL_HEIGHT) as f32;
            let top_left = [cx - half_w, cy - half_h];
            // The flat colour of a cell drawn without a picture.
            let colour = match cell.look {
                CellLook::Colour(colour) => Some(colour),
                CellLook::Tile { diamond, extra } => match self.placement(diamond) {
                    None => Some(MISSING_COLOUR),
                    Some(placed) => {
                        let quad = Quad {
                            bottom,
                            lift,
                            tint: cell.tint,
                        };
                        push_quad(&mut fill, top_left, placed, quad);
                        if let Some((id, offset)) = extra
                            && let Some(placed) = self.placement(id)
                        {
                            let corner = [
                                top_left[0] + offset[0] as f32,
                                top_left[1] + offset[1] as f32,
                            ];
                            push_quad(&mut fill, corner, placed, quad);
                        }
                        None
                    }
                },
            };
            let top = [cx, cy - half_h];
            let right = [cx + half_w, cy];
            let bottom_corner = [cx, cy + half_h];
            let left = [cx - half_w, cy];
            let outline = match colour {
                Some([r, g, b]) => {
                    let colour = [r, g, b, u8::MAX];
                    let vertex = |world| Vertex {
                        world,
                        texel: [0.0; 2],
                        colour,
                        bottom,
                        kind: KIND_COLOUR,
                        lift,
                        tint: cell.tint,
                    };
                    for corner in [top, right, bottom_corner, top, bottom_corner, left] {
                        fill.push(vertex(corner));
                    }
                    colour.map(|c| (c as f32 * GRID_DARKEN) as u8)
                }
                None => TILE_OUTLINE,
            };
            for world in [
                top,
                right,
                right,
                bottom_corner,
                bottom_corner,
                left,
                left,
                top,
            ] {
                lines.push(LineVertex {
                    world,
                    colour: outline,
                });
            }
        }
        let fill_vertices = fill.len() as u32;
        self.mesh = Some(Mesh {
            fill: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("terrain fill"),
                contents: bytemuck::cast_slice(&fill),
                usage: wgpu::BufferUsages::VERTEX,
            }),
            fill_vertices,
            lines: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("terrain lines"),
                contents: bytemuck::cast_slice(&lines),
                usage: wgpu::BufferUsages::VERTEX,
            }),
            line_vertices: lines.len() as u32,
        });
    }

    fn placement(&self, id: PictureId) -> Option<Placement> {
        self.placements.get(id as usize).copied()
    }

    /// Draws the cells; `pan` moves the world origin from the viewport centre, in pixels.
    /// `outlines` adds each cell's diamond outline.
    pub fn draw(
        &self,
        queue: &wgpu::Queue,
        pass: &mut wgpu::RenderPass<'_>,
        viewport: [u32; 2],
        pan: [f32; 2],
        outlines: bool,
    ) {
        let Some(mesh) = &self.mesh else {
            return;
        };
        let [width, height] = viewport.map(|v| v.max(1) as f32);
        let pan = snap_pan(viewport, pan);
        queue.write_buffer(
            &self.uniforms,
            0,
            bytemuck::cast_slice(&[width, height, pan[0], pan[1]]),
        );
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.set_pipeline(&self.fill_pipeline);
        pass.set_vertex_buffer(0, mesh.fill.slice(..));
        pass.draw(0..mesh.fill_vertices, 0..1);
        if outlines {
            pass.set_pipeline(&self.line_pipeline);
            pass.set_vertex_buffer(0, mesh.lines.slice(..));
            pass.draw(0..mesh.line_vertices, 0..1);
        }
    }
}

/// What every vertex of a cell's pictures shares.
#[derive(Clone, Copy)]
struct Quad {
    bottom: f32,
    lift: f32,
    tint: [u8; 4],
}

/// Two triangles covering a placed picture with its top-left corner at `corner` in the world.
fn push_quad(vertices: &mut Vec<Vertex>, corner: [f32; 2], placed: Placement, quad: Quad) {
    let Quad { bottom, lift, tint } = quad;
    let [w, h] = placed.size.map(|v| v as f32);
    let [u, v] = placed.corner.map(|v| v as f32);
    let vertex = |dx: f32, dy: f32| Vertex {
        world: [corner[0] + dx, corner[1] + dy],
        texel: [u + dx, v + dy],
        colour: [0; 4],
        bottom,
        kind: KIND_TILE,
        lift,
        tint,
    };
    for (dx, dy) in [(0.0, 0.0), (w, 0.0), (w, h), (0.0, 0.0), (w, h), (0.0, h)] {
        vertices.push(vertex(dx, dy));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cell_screen_positions() {
        assert_eq!(cell_screen_center(0, 0, 0), [0, 0]);
        assert_eq!(cell_screen_center(1, 0, 0), [30, 15]);
        assert_eq!(cell_screen_center(0, 1, 0), [-30, 15]);
        assert_eq!(cell_screen_center(2, 2, 3), [0, 60 - 45]);
    }

    #[test]
    fn snap_pan_puts_the_origin_on_a_whole_pixel() {
        for viewport in [[64, 64], [63, 63], [1, 1]] {
            for pan in [[0.5, 0.25], [-3.5, 7.75], [0.0, 0.0]] {
                let snapped = snap_pan(viewport, pan);
                for axis in 0..2 {
                    let origin = viewport[axis] as f32 / 2.0 + snapped[axis];
                    assert_eq!(origin, origin.round(), "{viewport:?} {pan:?}");
                    assert!((snapped[axis] - pan[axis]).abs() <= 0.5);
                }
            }
        }
    }

    #[test]
    fn ground_depth_is_smaller_for_nearer_rows() {
        assert!(ground_depth(100.0) < ground_depth(50.0));
        assert_eq!(ground_depth(0.0), 0.5);
        assert!((0.0..=1.0).contains(&ground_depth(-1e9)));
        assert!((0.0..=1.0).contains(&ground_depth(1e9)));
    }
}
