//! Draws many palette-indexed sprites (terrain objects now; overlays, buildings and units later)
//! over the terrain in one pass: shadows first, then bodies, each back to front. Sprites test
//! and write the same ground depth terrain writes, so nearer terrain hides them per pixel.

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::DEPTH_FORMAT;
use crate::terrain::atlas::{AtlasFull, GrowingPack};
use crate::terrain::{CELL_HEIGHT, snap_pan};

/// Rows a sprite counts as nearer than the row it stands on, so the flat ground of its own cell
/// does not cut the part hanging below that row, while terrain a cell nearer still hides it.
pub const SPRITE_DEPTH_SLACK: i32 = CELL_HEIGHT / 2;
/// How much a shadow darkens what is under it; keep in step with `sprites.wgsl`.
pub const SHADOW_DARKEN: f32 = 0.5;
const PALETTE_SIZE: u32 = 256;
const QUAD_VERTICES: u32 = 6;

/// A frame's palette indices, row by row; index 0 is transparent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpriteFrame {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    /// What lit sprites of this frame are shaded with; `None` for flat pictures.
    pub lit: Option<LitPixels>,
}

/// Per pixel of a frame, row by row: the surface normal, each component encoded as
/// `(n + 1) · 127.5` (as voxel-bake writes them), and how many rows nearer than the sprite's
/// ground row the pixel's own ground lies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LitPixels {
    pub normals: Vec<[u8; 3]>,
    pub rows: Vec<i16>,
}

/// How lit sprites are shaded: `colour × (ambient + diffuse × max(n·l, 0))` plus
/// `specular × max(n·h, 0)^shininess` towards white, where `l` is `direction` (towards the
/// light, length 1) and `h` lies halfway between it and the view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lighting {
    pub direction: [f32; 3],
    pub ambient: f32,
    pub diffuse: f32,
    pub specular: f32,
    pub shininess: f32,
}

/// Towards the camera in the bake's world space, for highlights: `(sin yaw · cos pitch,
/// cos yaw · cos pitch, sin pitch)` at yaw 45° and pitch 30°. Keep in step with `sprites.wgsl`.
pub const VIEW_DIRECTION: [f32; 3] = [0.61237244, 0.61237244, 0.5];

/// Lighting that leaves colours as the palette gives them, until [`SpriteRenderer::set_lighting`].
const NEUTRAL_LIGHTING: Lighting = Lighting {
    direction: [0.0, 0.0, 1.0],
    ambient: 1.0,
    diffuse: 0.0,
    specular: 0.0,
    shininess: 1.0,
};

/// The lighting uniform: direction and ambient, then diffuse, specular and shininess.
fn lighting_uniform(lighting: Lighting) -> [f32; 8] {
    let [x, y, z] = lighting.direction;
    [
        x,
        y,
        z,
        lighting.ambient,
        lighting.diffuse,
        lighting.specular,
        lighting.shininess,
        0.0,
    ]
}

/// Index of a frame in the slice given to [`SpriteRenderer::set_frames`].
pub type FrameId = u32;
/// Index of a palette in the slice given to [`SpriteRenderer::set_frames`].
pub type PaletteId = u8;

/// One sprite to draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sprite {
    pub frame: FrameId,
    /// The frame's top-left corner in world pixels.
    pub top_left: [i32; 2],
    /// The screen row of the ground the sprite stands on, in world pixels, as that ground would
    /// lie at level 0 (terrain depth counts rows the same way), at the frame's left and right
    /// edge; the depth runs linearly between them. Equal for an upright object; different for
    /// one half of a building, which slopes along a foundation edge.
    pub ground_rows: [i32; 2],
    /// Drawn as a shadow: every non-transparent pixel darkens what is under it.
    pub shadow: bool,
    /// The palette the body's indices are looked up in.
    pub palette: PaletteId,
    /// The owner's colour, painted on the indices of [`TEAM_RANGE`]; `None` keeps the palette's.
    pub remap: Option<[u8; 3]>,
    /// For a sprite that lies on the ground where it hangs past its own rows (a building over
    /// the cells in front of its foundation): the lift of that ground, in pixels (`level × 15`).
    /// A pixel's depth is then at least its own screen row plus the lift (and
    /// [`FLOOR_SLACK`]), as the ground under it, so flat ground in front does not cut it;
    /// raised ground still does.
    pub floor: Option<i32>,
    /// Shaded by the lighting from its frame's normals, each pixel at its own depth row (the
    /// sprite's plus the frame's row offset); ignored for a frame without [`LitPixels`].
    pub lit: bool,
}

/// Rows a pixel of a sprite lying on the ground counts as nearer than its own row: a flat
/// tile's z data puts its ground up to 3 rows nearer than the pixel's row.
pub const FLOOR_SLACK: i32 = 4;

/// Palette indices that take the owner's colour.
pub const TEAM_RANGE: std::ops::RangeInclusive<u8> = 16..=31;

/// The colour of a team-range index whose palette colour is `palette_rgb`, for an owner of
/// colour `owner`: the owner's colour at the palette colour's brightness (its largest channel),
/// so the range keeps its light-to-dark ramp. The shader does the same in `fs_body`.
pub fn remap_colour(palette_rgb: [u8; 3], owner: [u8; 3]) -> [u8; 3] {
    let brightness = f32::from(palette_rgb.into_iter().max().unwrap_or(0)) / 255.0;
    owner.map(|channel| (f32::from(channel) * brightness).round() as u8)
}

impl Sprite {
    /// The row it sorts by: the nearer of its edges.
    pub fn sort_row(&self) -> i32 {
        self.ground_rows[0].max(self.ground_rows[1])
    }
}

/// The instance data of `sprite`, whose frame is at `placed` in the atlas.
fn instance(sprite: &Sprite, placed: Placement) -> Instance {
    Instance {
        top_left: sprite.top_left.map(|v| v as f32),
        size: placed.size.map(|v| v as f32),
        atlas_corner: placed.corner.map(|v| v as f32),
        depth_rows: sprite
            .ground_rows
            .map(|row| (row + SPRITE_DEPTH_SLACK) as f32),
        palette_row: f32::from(sprite.palette),
        remap: match sprite.remap {
            Some([r, g, b]) => [r, g, b, u8::MAX].map(|v| f32::from(v) / 255.0),
            None => [0.0; 4],
        },
        floor: match sprite.floor {
            Some(lift) => [(lift + FLOOR_SLACK) as f32, 1.0],
            None => [0.0; 2],
        },
        lit: [sprite.lit && placed.lit, placed.lit].map(|yes| if yes { 1.0 } else { 0.0 }),
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Instance {
    top_left: [f32; 2],
    size: [f32; 2],
    atlas_corner: [f32; 2],
    /// The depth row at the left and the right edge.
    depth_rows: [f32; 2],
    /// The palette's row in the palette texture.
    palette_row: f32,
    /// The owner's colour, 0 to 1, with 1 in the last place when the sprite is remapped.
    remap: [f32; 4],
    /// The ground's lift plus [`FLOOR_SLACK`], then 1 when the sprite lies on the ground.
    floor: [f32; 2],
    /// 1 when the sprite is lit and its frame has normals, then 1 when its frame is in the lit
    /// atlas.
    lit: [f32; 2],
}

#[derive(Clone, Copy)]
struct Placement {
    corner: [u32; 2],
    size: [u32; 2],
    /// Whether the frame has [`LitPixels`].
    lit: bool,
}

/// One texture of an atlas: what a texel of it is and how it is made of a frame's pixels.
struct LayerKind {
    label: &'static str,
    format: wgpu::TextureFormat,
    texel_size: u32,
    /// The texels of a frame, row by row.
    texels: fn(&SpriteFrame) -> Vec<u8>,
}

const FLAT_LAYERS: [LayerKind; 1] = [LayerKind {
    label: "sprites flat atlas",
    format: wgpu::TextureFormat::R8Uint,
    texel_size: 1,
    texels: indices,
}];

/// Palette indices, normals and row offsets.
const LIT_LAYERS: [LayerKind; 3] = [
    LayerKind {
        label: "sprites lit atlas",
        format: wgpu::TextureFormat::R8Uint,
        texel_size: 1,
        texels: indices,
    },
    LayerKind {
        label: "sprites normals",
        format: wgpu::TextureFormat::Rgba8Unorm,
        texel_size: 4,
        texels: |frame| {
            let normals = frame.lit.iter().flat_map(|lit| &lit.normals);
            normals.flat_map(|&[x, y, z]| [x, y, z, 0]).collect()
        },
    },
    LayerKind {
        label: "sprites rows",
        format: wgpu::TextureFormat::R16Sint,
        texel_size: 2,
        texels: |frame| {
            let rows = frame.lit.iter().flat_map(|lit| &lit.rows);
            rows.flat_map(|row| row.to_le_bytes()).collect()
        },
    },
];

fn indices(frame: &SpriteFrame) -> Vec<u8> {
    frame.pixels.clone()
}

/// Square textures packed alike, that frames are added to without touching those already there.
struct Atlas {
    kinds: &'static [LayerKind],
    pack: GrowingPack,
    textures: Vec<wgpu::Texture>,
}

impl Atlas {
    /// An atlas as large as `pack`, with nothing in it yet.
    fn new(device: &wgpu::Device, kinds: &'static [LayerKind], pack: GrowingPack) -> Atlas {
        Atlas {
            kinds,
            textures: Self::textures(device, kinds, pack.side()),
            pack,
        }
    }

    fn textures(device: &wgpu::Device, kinds: &[LayerKind], side: u32) -> Vec<wgpu::Texture> {
        kinds
            .iter()
            .map(|kind| texture(device, kind.label, [side; 2], kind.format))
            .collect()
    }

    /// Takes `pack`, in which more has been placed since; when it has grown, the GPU copies what
    /// was there into larger textures. Returns whether they are new.
    fn grow(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, pack: GrowingPack) -> bool {
        let grown = pack.side() != self.pack.side();
        if grown {
            let larger = Self::textures(device, self.kinds, pack.side());
            let mut encoder = device.create_command_encoder(&Default::default());
            for (old, new) in self.textures.iter().zip(&larger) {
                encoder.copy_texture_to_texture(
                    old.as_image_copy(),
                    new.as_image_copy(),
                    old.size(),
                );
            }
            queue.submit([encoder.finish()]);
            self.textures = larger;
        }
        self.pack = pack;
        grown
    }

    /// Writes `frame` at `corner`.
    fn write(&self, queue: &wgpu::Queue, frame: &SpriteFrame, corner: [u32; 2]) {
        if frame.width == 0 || frame.height == 0 {
            return;
        }
        for (kind, texture) in self.kinds.iter().zip(&self.textures) {
            let mut texels = (kind.texels)(frame);
            // Pixels a frame lacks are transparent.
            texels.resize((frame.width * frame.height * kind.texel_size) as usize, 0);
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    origin: wgpu::Origin3d {
                        x: corner[0],
                        y: corner[1],
                        z: 0,
                    },
                    ..texture.as_image_copy()
                },
                &texels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(frame.width * kind.texel_size),
                    rows_per_image: None,
                },
                wgpu::Extent3d {
                    width: frame.width,
                    height: frame.height,
                    depth_or_array_layers: 1,
                },
            );
        }
    }
}

/// The frame atlases. Flat frames, most of them, have one of their own without normals and rows.
struct Atlases {
    flat: Atlas,
    lit: Atlas,
}

impl Atlases {
    fn new(device: &wgpu::Device, flat: GrowingPack, lit: GrowingPack) -> Atlases {
        Atlases {
            flat: Atlas::new(device, &FLAT_LAYERS, flat),
            lit: Atlas::new(device, &LIT_LAYERS, lit),
        }
    }

    /// Writes each frame where it was placed.
    fn write(&self, queue: &wgpu::Queue, frames: &[SpriteFrame], placements: &[Placement]) {
        for (frame, placed) in frames.iter().zip(placements) {
            let atlas = if placed.lit { &self.lit } else { &self.flat };
            atlas.write(queue, frame, placed.corner);
        }
    }
}

/// Places `frames` in the packs of their atlases.
fn place(
    flat: &mut GrowingPack,
    lit: &mut GrowingPack,
    frames: &[SpriteFrame],
) -> Result<Vec<Placement>, AtlasFull> {
    let corners_of = |pack: &mut GrowingPack, lit: bool| {
        let sizes: Vec<[u32; 2]> = frames
            .iter()
            .filter(|frame| frame.lit.is_some() == lit)
            .map(|frame| [frame.width, frame.height])
            .collect();
        pack.place_all(&sizes).map(Vec::into_iter)
    };
    let mut flat = corners_of(flat, false)?;
    let mut lit = corners_of(lit, true)?;
    Ok(frames
        .iter()
        .filter_map(|frame| {
            let is_lit = frame.lit.is_some();
            Some(Placement {
                corner: if is_lit { &mut lit } else { &mut flat }.next()?,
                size: [frame.width, frame.height],
                lit: is_lit,
            })
        })
        .collect())
}

struct Batch {
    instances: wgpu::Buffer,
    shadows: u32,
    total: u32,
}

/// Draws sprites into a render pass that has a colour and a depth attachment, after terrain.
pub struct SpriteRenderer {
    body_pipeline: wgpu::RenderPipeline,
    shadow_pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    uniforms: wgpu::Buffer,
    lighting: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    palette: wgpu::Texture,
    /// How many palettes the palette texture holds, one per row.
    palettes: usize,
    atlases: Atlases,
    placements: Vec<Placement>,
    max_side: u32,
    batch: Option<Batch>,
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
        usage: wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_DST
            | wgpu::TextureUsages::COPY_SRC,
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

impl SpriteRenderer {
    pub fn new(device: &wgpu::Device, color_format: wgpu::TextureFormat) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sprites"),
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
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                texture_entry(4, wgpu::TextureSampleType::Float { filterable: false }),
                texture_entry(5, wgpu::TextureSampleType::Sint),
                texture_entry(6, wgpu::TextureSampleType::Uint),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sprites"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let shader = device.create_shader_module(wgpu::include_wgsl!("sprites.wgsl"));
        // Bodies pass at equal depth, so that of two sprites on one row the later drawn is on
        // top, as the back-to-front order intends. Shadows only fall on what lies behind them.
        let pipeline = |label, entry_point, blend, write_depth, compare| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_sprite"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: size_of::<Instance>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &wgpu::vertex_attr_array![
                            0 => Float32x2, 1 => Float32x2, 2 => Float32x2, 3 => Float32x2,
                            4 => Float32, 5 => Float32x4, 6 => Float32x2, 7 => Float32x2
                        ],
                    })],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(write_depth),
                    depth_compare: Some(compare),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry_point),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: color_format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let body_pipeline = pipeline(
            "sprite bodies",
            "fs_body",
            None,
            true,
            wgpu::CompareFunction::LessEqual,
        );
        let shadow_pipeline = pipeline(
            "sprite shadows",
            "fs_shadow",
            Some(wgpu::BlendState::ALPHA_BLENDING),
            false,
            wgpu::CompareFunction::Less,
        );
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sprites view"),
            size: size_of::<[f32; 4]>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let palette = texture(
            device,
            "sprites palette",
            [PALETTE_SIZE, 1],
            wgpu::TextureFormat::Rgba8Unorm,
        );
        let lighting = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("sprites lighting"),
            contents: bytemuck::cast_slice(&lighting_uniform(NEUTRAL_LIGHTING)),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let max_side = device.limits().max_texture_dimension_2d;
        let pack = GrowingPack::new(max_side);
        let atlases = Atlases::new(device, pack.clone(), pack);
        let bind_group = Self::bind(device, &layout, &uniforms, &lighting, &atlases, &palette);
        Self {
            body_pipeline,
            shadow_pipeline,
            layout,
            uniforms,
            lighting,
            bind_group,
            palette,
            palettes: 0,
            atlases,
            placements: Vec::new(),
            max_side,
            batch: None,
        }
    }

    fn bind(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        uniforms: &wgpu::Buffer,
        lighting: &wgpu::Buffer,
        atlases: &Atlases,
        palette: &wgpu::Texture,
    ) -> wgpu::BindGroup {
        let view = |texture: &wgpu::Texture| texture.create_view(&Default::default());
        // In the order of `FLAT_LAYERS` and `LIT_LAYERS`.
        let (flat, lit) = (&atlases.flat.textures, &atlases.lit.textures);
        let (indices, palette) = (view(&flat[0]), view(palette));
        let (lit_indices, normals, rows) = (view(&lit[0]), view(&lit[1]), view(&lit[2]));
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sprites"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniforms.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&indices),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&palette),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: lighting.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&normals),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(&rows),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(&lit_indices),
                },
            ],
        })
    }

    /// Sets how lit sprites are shaded, from the next draw on.
    pub fn set_lighting(&self, queue: &wgpu::Queue, lighting: Lighting) {
        queue.write_buffer(
            &self.lighting,
            0,
            bytemuck::cast_slice(&lighting_uniform(lighting)),
        );
    }

    /// Uploads every frame into the atlas, and the palettes; frame and palette ids are indices
    /// into `frames` and `palettes`. Replaces earlier frames and palettes. Call before
    /// [`Self::set_sprites`].
    pub fn set_frames(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frames: &[SpriteFrame],
        palettes: &[palette::Palette],
    ) -> Result<(), AtlasFull> {
        let empty = GrowingPack::new(self.max_side);
        let (mut flat, mut lit) = (empty.clone(), empty);
        self.placements = place(&mut flat, &mut lit, frames)?;
        self.atlases = Atlases::new(device, flat, lit);
        self.atlases.write(queue, frames, &self.placements);
        // Ids past `PaletteId::MAX` cannot be named by a sprite.
        let palettes = &palettes[..palettes.len().min(usize::from(PaletteId::MAX) + 1)];
        let rows = palettes.len().max(1) as u32;
        self.palette = texture(
            device,
            "sprites palette",
            [PALETTE_SIZE, rows],
            wgpu::TextureFormat::Rgba8Unorm,
        );
        let rgba: Vec<u8> = palettes
            .iter()
            .flatten()
            .flat_map(|&[r, g, b]| [r, g, b, u8::MAX])
            .collect();
        if !rgba.is_empty() {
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
        }
        self.palettes = palettes.len();
        self.rebind(device);
        Ok(())
    }

    /// Uploads `frames` after those uploaded already, which stay as they are: their ids go on
    /// from theirs. Costs only the new frames, so it is fit for use during play. On an error
    /// nothing is added.
    pub fn add_frames(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frames: &[SpriteFrame],
    ) -> Result<(), AtlasFull> {
        let mut flat = self.atlases.flat.pack.clone();
        let mut lit = self.atlases.lit.pack.clone();
        let placements = place(&mut flat, &mut lit, frames)?;
        let flat_grew = self.atlases.flat.grow(device, queue, flat);
        let lit_grew = self.atlases.lit.grow(device, queue, lit);
        if flat_grew || lit_grew {
            self.rebind(device);
        }
        self.atlases.write(queue, frames, &placements);
        self.placements.extend(placements);
        Ok(())
    }

    /// How many frames are uploaded.
    pub fn frame_count(&self) -> usize {
        self.placements.len()
    }

    /// Binds the textures as they are now.
    fn rebind(&mut self, device: &wgpu::Device) {
        self.bind_group = Self::bind(
            device,
            &self.layout,
            &self.uniforms,
            &self.lighting,
            &self.atlases,
            &self.palette,
        );
    }

    /// Replaces the sprites to draw. Shadows are drawn first, then bodies, each back to front by
    /// ground row; sprites whose frame or palette was not uploaded are left out.
    pub fn set_sprites(&mut self, device: &wgpu::Device, sprites: &[Sprite]) {
        let mut sorted: Vec<Sprite> = sprites
            .iter()
            .filter(|sprite| (sprite.frame as usize) < self.placements.len())
            .filter(|sprite| usize::from(sprite.palette) < self.palettes)
            .copied()
            .collect();
        sorted.sort_by_key(|s| (!s.shadow, s.sort_row(), s.top_left[0]));
        if sorted.is_empty() {
            self.batch = None;
            return;
        }
        let instances: Vec<Instance> = sorted
            .iter()
            .map(|sprite| instance(sprite, self.placements[sprite.frame as usize]))
            .collect();
        self.batch = Some(Batch {
            instances: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("sprites"),
                contents: bytemuck::cast_slice(&instances),
                usage: wgpu::BufferUsages::VERTEX,
            }),
            shadows: sorted.iter().filter(|s| s.shadow).count() as u32,
            total: sorted.len() as u32,
        });
    }

    /// Draws the sprites; `pan` moves the world origin from the viewport centre, in pixels.
    pub fn draw(
        &self,
        queue: &wgpu::Queue,
        pass: &mut wgpu::RenderPass<'_>,
        viewport: [u32; 2],
        pan: [f32; 2],
    ) {
        let Some(batch) = &self.batch else {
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
        pass.set_vertex_buffer(0, batch.instances.slice(..));
        pass.set_pipeline(&self.shadow_pipeline);
        pass.draw(0..QUAD_VERTICES, 0..batch.shadows);
        pass.set_pipeline(&self.body_pipeline);
        pass.draw(0..QUAD_VERTICES, batch.shadows..batch.total);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sprite(ground_rows: [i32; 2]) -> Sprite {
        Sprite {
            frame: 0,
            top_left: [0, 0],
            ground_rows,
            shadow: false,
            palette: 0,
            remap: None,
            floor: None,
            lit: false,
        }
    }

    #[test]
    fn instance_is_lit_only_when_the_sprite_asks_and_the_frame_has_normals() {
        let flat = Placement {
            corner: [0, 0],
            size: [1, 1],
            lit: false,
        };
        let with_normals = Placement { lit: true, ..flat };
        let lit = Sprite {
            lit: true,
            ..sprite([0, 0])
        };
        assert_eq!(instance(&lit, with_normals).lit, [1.0, 1.0]);
        assert_eq!(instance(&lit, flat).lit, [0.0, 0.0]);
        assert_eq!(instance(&sprite([0, 0]), with_normals).lit, [0.0, 1.0]);
    }

    #[test]
    fn lighting_uniform_packs_direction_then_terms() {
        let lighting = Lighting {
            direction: [0.0, 0.6, 0.8],
            ambient: 0.1,
            diffuse: 0.2,
            specular: 0.3,
            shininess: 4.0,
        };
        assert_eq!(
            lighting_uniform(lighting),
            [0.0, 0.6, 0.8, 0.1, 0.2, 0.3, 4.0, 0.0]
        );
    }

    #[test]
    fn remap_keeps_the_ramp_order_and_tints_toward_the_owner() {
        let owner = [0, 0, 200];
        let bright = remap_colour([252, 0, 0], owner);
        let dark = remap_colour([60, 0, 0], owner);
        assert!(bright[2] > dark[2]);
        assert_eq!([bright[0], bright[1]], [0, 0]);
        assert!(bright[2].abs_diff(198) <= 1, "{bright:?}");
    }

    #[test]
    fn remap_of_black_is_black() {
        assert_eq!(remap_colour([0, 0, 0], [255, 255, 255]), [0, 0, 0]);
    }

    #[test]
    fn instance_carries_the_remap() {
        let placed = Placement {
            corner: [0, 0],
            size: [1, 1],
            lit: false,
        };
        let remapped = Sprite {
            remap: Some([255, 0, 51]),
            ..sprite([0, 0])
        };
        assert_eq!(instance(&remapped, placed).remap, [1.0, 0.0, 0.2, 1.0]);
        assert_eq!(instance(&sprite([0, 0]), placed).remap, [0.0; 4]);
    }

    #[test]
    fn sloped_sprites_sort_by_their_nearer_edge() {
        assert_eq!(sprite([10, 30]).sort_row(), 30);
        assert_eq!(sprite([30, 10]).sort_row(), 30);
        assert_eq!(sprite([5, 5]).sort_row(), 5);
    }

    #[test]
    fn instance_carries_both_rows_with_slack() {
        let placed = Placement {
            corner: [1, 2],
            size: [3, 4],
            lit: false,
        };
        let instance = instance(&sprite([10, 30]), placed);
        assert_eq!(
            instance.depth_rows,
            [
                (10 + SPRITE_DEPTH_SLACK) as f32,
                (30 + SPRITE_DEPTH_SLACK) as f32
            ]
        );
    }
}
