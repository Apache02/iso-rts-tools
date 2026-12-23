use gfx::border::{BORDER_COLOUR, BORDER_WIDTH, BorderRenderer};
use gfx::labels::{GlyphAtlas, Label, LabelRenderer};
use gfx::shrink::Shrinker;
use gfx::sprites::{FrameId, Lighting, LitPixels, Sprite, SpriteFrame, SpriteRenderer};
use gfx::terrain::{
    CellLook, MISSING_COLOUR, NO_TINT, PictureId, TerrainCell, TerrainRenderer, TilePicture,
    ground_depth,
};
use gfx::{DEPTH_FORMAT, DEPTH_RANGE, Renderer, Scene, depth_to_ndc};
use std::sync::Mutex;
use voxel_bake::{Frame, GAME_PITCH, GAME_YAW, View};

const SIZE: u32 = 64;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const BACKGROUND: [u8; 3] = [0x3a, 0x3f, 0x44];
const LIGHT: [f32; 3] = [0.0, 0.0, 1.0];
const NORMAL_TOWARDS_LIGHT: [u8; 3] = [128, 128, 255];
const NORMAL_AWAY_FROM_LIGHT: [u8; 3] = [128, 128, 0];
/// Inside a centred 20×20 frame, away from the grid lines through the centre.
const OFF_GRID: (u32, u32) = (32, 26);
const NEAR: f32 = -10.0;

struct Ctx {
    device: wgpu::Device,
    queue: wgpu::Queue,
}

fn ctx() -> Ctx {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter =
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
            .unwrap_or_else(|_| panic!("no wgpu adapter"));
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap();
    Ctx { device, queue }
}

fn frame(side: u32, index: u8, normal: [u8; 3], depth: f32) -> Frame {
    let area = (side * side) as usize;
    Frame {
        width: side,
        height: side,
        origin: [side as i32 / 2, side as i32 / 2],
        color: vec![index; area],
        normal: vec![normal; area],
        depth: vec![depth; area],
        ground: vec![0.0; area],
    }
}

fn scene(team_color: Option<[u8; 3]>) -> Scene {
    Scene {
        view: View {
            yaw: GAME_YAW,
            pitch: GAME_PITCH,
            facing: 0,
            pixels_per_voxel: 2,
            ramp: 0,
        },
        pan: [0.0, 0.0],
        viewport: [SIZE, SIZE],
        cell_size: 40,
        light_dir: LIGHT,
        team_color,
        remap: (16, 31),
    }
}

fn palette_with(entries: &[(usize, [u8; 3])]) -> palette::Palette {
    let mut palette = [[0u8; 3]; 256];
    for (index, color) in entries {
        palette[*index] = *color;
    }
    palette
}

/// Creating Vulkan devices from several threads at once segfaults in the driver.
static GPU: Mutex<()> = Mutex::new(());

fn render(palette: &palette::Palette, frame: &Frame, scene: &Scene) -> Vec<[u8; 3]> {
    let _guard = GPU.lock().unwrap();
    let Ctx { device, queue } = ctx();
    let mut renderer = Renderer::new(&device, FORMAT);
    renderer.set_palette(&queue, palette);
    renderer.set_frame(&device, &queue, frame);
    read_back(&device, &queue, |encoder, color, depth| {
        renderer.draw(&device, &queue, encoder, color, depth, scene)
    })
}

/// Draws into a `SIZE`×`SIZE` colour target with depth and returns its pixels.
fn read_back(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    draw: impl FnOnce(&mut wgpu::CommandEncoder, &wgpu::TextureView, &wgpu::TextureView),
) -> Vec<[u8; 3]> {
    read_back_with_depth(device, queue, draw).0
}

/// Like [`read_back`], also returning the depth buffer.
fn read_back_with_depth(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    draw: impl FnOnce(&mut wgpu::CommandEncoder, &wgpu::TextureView, &wgpu::TextureView),
) -> (Vec<[u8; 3]>, Vec<f32>) {
    let (pixels, depths) = read_back_rgba(device, queue, draw);
    (
        pixels.iter().map(|&[r, g, b, _]| [r, g, b]).collect(),
        depths,
    )
}

/// Like [`read_back_with_depth`], keeping the colour target's alpha.
fn read_back_rgba(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    draw: impl FnOnce(&mut wgpu::CommandEncoder, &wgpu::TextureView, &wgpu::TextureView),
) -> (Vec<[u8; 4]>, Vec<f32>) {
    let extent = wgpu::Extent3d {
        width: SIZE,
        height: SIZE,
        depth_or_array_layers: 1,
    };
    let target = |format, usage| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
    };
    let color = target(
        FORMAT,
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
    );
    let depth = target(
        DEPTH_FORMAT,
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
    );
    let color_view = color.create_view(&Default::default());
    let depth_view = depth.create_view(&Default::default());

    let row = SIZE * 4;
    let buffer = || {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (row * SIZE) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        })
    };
    let (color_buffer, depth_buffer) = (buffer(), buffer());
    let mut encoder = device.create_command_encoder(&Default::default());
    draw(&mut encoder, &color_view, &depth_view);
    for (source, buffer) in [
        (color.as_image_copy(), &color_buffer),
        (
            wgpu::TexelCopyTextureInfo {
                aspect: wgpu::TextureAspect::DepthOnly,
                ..depth.as_image_copy()
            },
            &depth_buffer,
        ),
    ] {
        encoder.copy_texture_to_buffer(
            source,
            wgpu::TexelCopyBufferInfo {
                buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            extent,
        );
    }
    queue.submit([encoder.finish()]);
    for buffer in [&color_buffer, &depth_buffer] {
        buffer.map_async(wgpu::MapMode::Read, .., |result| result.unwrap());
    }
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let pixels = color_buffer.get_mapped_range(..).unwrap();
    let depths = depth_buffer.get_mapped_range(..).unwrap();
    (
        pixels.as_chunks::<4>().0.to_vec(),
        depths
            .as_chunks::<4>()
            .0
            .iter()
            .map(|d| f32::from_le_bytes(*d))
            .collect(),
    )
}

fn at(pixels: &[[u8; 3]], (x, y): (u32, u32)) -> [u8; 3] {
    pixels[(y * SIZE + x) as usize]
}

const RED: [u8; 3] = [255, 0, 0];

#[test]
fn depth_mapping() {
    assert_eq!(depth_to_ndc(0.0), 0.5);
    assert_eq!(depth_to_ndc(-1e9), 0.0);
    assert_eq!(depth_to_ndc(1e9), 1.0);
}

#[test]
fn opaque_pixel_uses_palette_and_light() {
    let pixels = render(
        &palette_with(&[(5, RED)]),
        &frame(20, 5, NORMAL_TOWARDS_LIGHT, NEAR),
        &scene(None),
    );
    assert_eq!(at(&pixels, OFF_GRID), RED);
}

#[test]
fn surface_facing_away_gets_ambient_only() {
    let pixels = render(
        &palette_with(&[(5, RED)]),
        &frame(20, 5, NORMAL_AWAY_FROM_LIGHT, NEAR),
        &scene(None),
    );
    let red = at(&pixels, OFF_GRID)[0] as i32;
    assert!((red - 115).abs() <= 2, "red = {red}");
}

#[test]
fn index_zero_is_transparent() {
    let pixels = render(
        &palette_with(&[(0, RED)]),
        &frame(20, 0, NORMAL_TOWARDS_LIGHT, NEAR),
        &scene(None),
    );
    assert_eq!(at(&pixels, OFF_GRID), BACKGROUND);
}

fn non_red(pixels: &[[u8; 3]]) -> usize {
    pixels.iter().filter(|p| **p != RED).count()
}

#[test]
fn frag_depth_hides_pixel_behind_grid() {
    let palette = palette_with(&[(5, RED)]);
    let behind = render(
        &palette,
        &frame(SIZE, 5, NORMAL_TOWARDS_LIGHT, DEPTH_RANGE * 0.9),
        &scene(None),
    );
    assert!(non_red(&behind) > 0, "the grid must show through");
    let in_front = render(
        &palette,
        &frame(SIZE, 5, NORMAL_TOWARDS_LIGHT, -DEPTH_RANGE * 0.9),
        &scene(None),
    );
    assert_eq!(non_red(&in_front), 0);
}

#[test]
fn team_color_applies_in_remap() {
    let pixels = render(
        &palette_with(&[(16, [128, 128, 128]), (20, [128, 128, 128])]),
        &frame(20, 20, NORMAL_TOWARDS_LIGHT, NEAR),
        &scene(Some([0, 255, 0])),
    );
    assert_eq!(at(&pixels, OFF_GRID), [0, 255, 0]);
}

#[test]
fn team_color_scales_with_palette_brightness() {
    let pixels = render(
        &palette_with(&[(16, [200, 200, 200]), (20, [100, 100, 100])]),
        &frame(20, 20, NORMAL_TOWARDS_LIGHT, NEAR),
        &scene(Some([0, 255, 0])),
    );
    let green = at(&pixels, OFF_GRID)[1] as i32;
    assert!((green - 128).abs() <= 2, "green = {green}");
}

#[test]
fn team_color_skips_indices_outside_remap() {
    let pixels = render(
        &palette_with(&[(5, RED)]),
        &frame(20, 5, NORMAL_TOWARDS_LIGHT, NEAR),
        &scene(Some([0, 255, 0])),
    );
    assert_eq!(at(&pixels, OFF_GRID), RED);
}

#[test]
fn no_team_color_keeps_palette_in_remap() {
    let pixels = render(
        &palette_with(&[(20, RED)]),
        &frame(20, 20, NORMAL_TOWARDS_LIGHT, NEAR),
        &scene(None),
    );
    assert_eq!(at(&pixels, OFF_GRID), RED);
}

#[test]
fn empty_frame_draws_background() {
    let empty = Frame {
        width: 0,
        height: 0,
        origin: [0, 0],
        color: vec![],
        normal: vec![],
        depth: vec![],
        ground: vec![],
    };
    let pixels = render(&palette_with(&[]), &empty, &scene(None));
    assert_eq!(at(&pixels, OFF_GRID), BACKGROUND);
}

const CENTRE: (u32, u32) = (SIZE / 2, SIZE / 2);
/// Above the cell's top corner, which is 15 px above its centre.
const ABOVE_CELL: (u32, u32) = (SIZE / 2, SIZE / 2 - 22);

const NO_PAN: [f32; 2] = [0.0, 0.0];
const TILE_COLOUR: [u8; 3] = [10, 200, 30];
const EXTRA_COLOUR: [u8; 3] = [250, 250, 0];
const TILE_INDEX: u8 = 5;
const EXTRA_INDEX: u8 = 9;

/// An index in the team-colour range, and its colour in the test palette.
const TEAM_INDEX: u8 = 20;
const TEAM_COLOUR: [u8; 3] = [200, 40, 40];

fn terrain_palette() -> palette::Palette {
    palette_with(&[
        (TILE_INDEX as usize, TILE_COLOUR),
        (EXTRA_INDEX as usize, EXTRA_COLOUR),
        (TEAM_INDEX as usize, TEAM_COLOUR),
    ])
}

/// A `width`×`height` picture of one index and one z value.
fn picture(width: u32, height: u32, index: u8, z: u8) -> TilePicture {
    let area = (width * height) as usize;
    TilePicture {
        width,
        height,
        pixels: vec![index; area],
        z: vec![z; area],
    }
}

/// A plain cell at `x`, `y` on the ground.
fn cell(x: i32, y: i32, look: CellLook) -> TerrainCell {
    TerrainCell {
        x,
        y,
        level: 0,
        look,
        tint: NO_TINT,
    }
}

const TINT: [u8; 4] = [255, 0, 0, 128];

/// `base` with `TINT` blended over it by its alpha.
fn tinted(base: [u8; 3]) -> [u8; 3] {
    let alpha = f32::from(TINT[3]) / 255.0;
    std::array::from_fn(|i| {
        (f32::from(base[i]) * (1.0 - alpha) + f32::from(TINT[i]) * alpha).round() as u8
    })
}

fn assert_near(actual: [u8; 3], expected: [u8; 3]) {
    let close = (0..3).all(|i| actual[i].abs_diff(expected[i]) <= 2);
    assert!(close, "{actual:?} is not near {expected:?}");
}

#[test]
fn tint_blends_over_tile_and_colour_cells() {
    let colour = [20, 120, 220];
    for (pictures, look, base) in [
        (vec![picture(60, 30, TILE_INDEX, 0)], tile(0), TILE_COLOUR),
        (Vec::new(), CellLook::Colour(colour), colour),
    ] {
        let plain = cell(0, 0, look);
        let marked = TerrainCell {
            tint: TINT,
            ..plain
        };
        let (_, plain_depths) = draw_terrain(&pictures, &[plain], NO_PAN);
        let (pixels, depths) = draw_terrain(&pictures, &[marked], NO_PAN);
        assert_near(at(&pixels, CENTRE), tinted(base));
        assert_eq!(depths, plain_depths);
    }
}

/// Draws the cells with the pictures and returns colour and depth.
fn draw_terrain(
    pictures: &[TilePicture],
    cells: &[TerrainCell],
    pan: [f32; 2],
) -> (Vec<[u8; 3]>, Vec<f32>) {
    let _guard = GPU.lock().unwrap();
    let Ctx { device, queue } = ctx();
    let mut terrain = TerrainRenderer::new(&device, FORMAT);
    terrain
        .set_tiles(&device, &queue, pictures, &terrain_palette())
        .unwrap();
    terrain.set_cells(&device, cells);
    read_back_with_depth(&device, &queue, |encoder, color, depth| {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        terrain.draw(&queue, &mut pass, [SIZE, SIZE], pan, false);
    })
}

fn tile(diamond: PictureId) -> CellLook {
    CellLook::Tile {
        diamond,
        extra: None,
    }
}

#[test]
fn tile_pixels_use_the_palette() {
    let pictures = [picture(60, 30, TILE_INDEX, 0)];
    let (pixels, _) = draw_terrain(&pictures, &[cell(0, 0, tile(0))], NO_PAN);
    assert_eq!(at(&pixels, CENTRE), TILE_COLOUR);
    assert_eq!(at(&pixels, ABOVE_CELL), [0, 0, 0]);
}

#[test]
fn index_zero_in_a_tile_is_transparent() {
    let mut hole = picture(60, 30, TILE_INDEX, 0);
    // The picture pixel under the centre of the screen: the cell's top-left corner is 30, 15
    // pixels up and left of the centre.
    hole.pixels[15 * 60 + 30] = 0;
    let (pixels, _) = draw_terrain(&[hole], &[cell(0, 0, tile(0))], NO_PAN);
    assert_eq!(at(&pixels, CENTRE), [0, 0, 0]);
    assert_eq!(at(&pixels, (CENTRE.0 - 2, CENTRE.1)), TILE_COLOUR);
}

#[test]
fn a_nearer_cell_covers_the_extra_of_a_cell_behind_it() {
    // Cell (0, 0) has its centre at the screen centre (32, 32), its diamond's top-left corner at
    // (2, 17); its extra covers x 32..62, y 37..57. Cell (1, 0) is nearer and its diamond,
    // centred at (62, 47), covers (58, 45) too, as a raised cell in front covers a bridge
    // support rising behind it. Outside that diamond, at (40, 52), the extra stays.
    let pictures = [
        picture(60, 30, TILE_INDEX, 0),
        picture(30, 20, EXTRA_INDEX, 0),
        diamond_picture(TILE_INDEX),
    ];
    let with_extra = CellLook::Tile {
        diamond: 0,
        extra: Some((1, [30, 20])),
    };
    let cells = [cell(0, 0, with_extra), cell(1, 0, tile(2))];
    let (pixels, _) = draw_terrain(&pictures, &cells, NO_PAN);
    assert_eq!(at(&pixels, (58, 45)), TILE_COLOUR);
    assert_eq!(at(&pixels, (40, 52)), EXTRA_COLOUR);
}

#[test]
fn an_extra_covers_the_cells_behind_it() {
    // Cell (1, 1) is centred at (32, 62), its diamond's top-left corner at (2, 47); its extra
    // rises to x 17..47, y 17..37, over the diamond of cell (0, 0) behind it.
    let pictures = [
        picture(60, 30, TILE_INDEX, 0),
        picture(30, 20, EXTRA_INDEX, 0),
    ];
    let with_extra = CellLook::Tile {
        diamond: 0,
        extra: Some((1, [15, -30])),
    };
    let cells = [cell(1, 1, with_extra), cell(0, 0, tile(0))];
    let (pixels, _) = draw_terrain(&pictures, &cells, NO_PAN);
    assert_eq!(at(&pixels, CENTRE), EXTRA_COLOUR);
}

#[test]
fn terrain_writes_ground_depth() {
    let pictures = [picture(60, 30, TILE_INDEX, 10)];
    let (_, depths) = draw_terrain(&pictures, &[cell(0, 0, tile(0))], NO_PAN);
    // The diamond's bottom is 15 pixels below the cell centre; z lifts the ground 10 above it.
    let depth = depths[(CENTRE.1 * SIZE + CENTRE.0) as usize];
    assert!((depth - ground_depth(15.0 - 10.0)).abs() < 1e-6, "{depth}");
    assert_eq!(depths[(ABOVE_CELL.1 * SIZE + ABOVE_CELL.0) as usize], 1.0);
}

#[test]
fn raised_tile_writes_the_depth_it_would_have_at_level_zero() {
    // Raised by two levels (30 pixels) the cell is centred 30 rows up, at screen (32, 2); its
    // diamond's bottom is world row -15 and z lifts the ground 10 above it. Lowered to level 0,
    // that ground is at row -15 - 10 + 30 = 5: a raised cell counts as near as it lies.
    let pictures = [picture(60, 30, TILE_INDEX, 10)];
    let raised = TerrainCell {
        level: 2,
        ..cell(0, 0, tile(0))
    };
    let (_, depths) = draw_terrain(&pictures, &[raised], NO_PAN);
    let depth = depths[(10 * SIZE + CENTRE.0) as usize];
    assert!((depth - ground_depth(5.0)).abs() < 1e-6, "{depth}");
}

#[test]
fn raised_colour_cell_writes_the_depth_it_would_have_at_level_zero() {
    let raised = TerrainCell {
        level: 2,
        ..cell(0, 0, CellLook::Colour([200, 100, 50]))
    };
    let (_, depths) = draw_terrain(&[], &[raised], NO_PAN);
    // The centre of screen row 2 is world row -29.5, beside the raised cell's centre; at level 0
    // it is row 0.5. One row changes the depth by about 1.5e-5.
    let depth = depths[(2 * SIZE + CENTRE.0) as usize];
    assert!((depth - ground_depth(0.5)).abs() < 2e-6, "{depth}");
}

#[test]
fn missing_picture_draws_a_grey_diamond() {
    let (pixels, _) = draw_terrain(&[], &[cell(0, 0, tile(7))], NO_PAN);
    assert_eq!(at(&pixels, CENTRE), MISSING_COLOUR);
}

/// A 60×30 picture shaped like a stored tile diamond: rows 4, 8, …, 60, …, 4 wide, centred,
/// the last row empty.
fn diamond_picture(index: u8) -> TilePicture {
    let mut picture = picture(60, 30, 0, 0);
    for row in 0..29u32 {
        let width = if row <= 14 {
            4 * (row + 1)
        } else {
            4 * (29 - row)
        };
        let start = (60 - width) / 2;
        for column in start..start + width {
            picture.pixels[(row * 60 + column) as usize] = index;
        }
    }
    picture
}

#[test]
fn diamonds_meet_without_gaps_at_a_half_pixel_pan() {
    // A pan of half a pixel puts pixel centres on texel edges, where neighbouring tiles could
    // each round away from their shared edge.
    let mut cells = Vec::new();
    for x in -2..=2 {
        for y in -2..=2 {
            cells.push(cell(x, y, tile(0)));
        }
    }
    let (pixels, _) = draw_terrain(&[diamond_picture(TILE_INDEX)], &cells, [0.5, 0.5]);
    // The 5×5 cells cover a diamond around the centre; this square lies inside it.
    for y in 20..44 {
        for x in 20..44 {
            assert_eq!(at(&pixels, (x, y)), TILE_COLOUR, "gap at {x}, {y}");
        }
    }
}

#[test]
fn colour_cell_still_draws() {
    let _guard = GPU.lock().unwrap();
    let Ctx { device, queue } = ctx();
    let mut terrain = TerrainRenderer::new(&device, FORMAT);
    let colour = [200, 40, 40];
    terrain.set_cells(&device, &[cell(0, 0, CellLook::Colour(colour))]);
    let pixels = read_back(&device, &queue, |encoder, color, depth| {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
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
        terrain.draw(&queue, &mut pass, [SIZE, SIZE], [0.0, 0.0], true);
    });
    assert_eq!(at(&pixels, CENTRE), colour);
    assert_eq!(at(&pixels, ABOVE_CELL), [0, 0, 0]);
}

/// Terrain to draw under sprites: its pictures and cells.
struct Ground<'a> {
    pictures: &'a [TilePicture],
    cells: &'a [TerrainCell],
}

const NO_GROUND: Ground<'static> = Ground {
    pictures: &[],
    cells: &[],
};

/// The colour `TILE_INDEX` has in the second sprite palette.
const OTHER_TILE_COLOUR: [u8; 3] = [40, 60, 220];

/// The sprite palettes of the tests: the terrain test palette, then one that colours
/// `TILE_INDEX` differently.
fn sprite_palettes() -> [palette::Palette; 2] {
    [
        terrain_palette(),
        palette_with(&[(TILE_INDEX as usize, OTHER_TILE_COLOUR)]),
    ]
}

/// Draws terrain, then sprites with [`sprite_palettes`], in one pass; returns the colours.
fn draw_sprites(ground: Ground, frames: &[SpriteFrame], sprites: &[Sprite]) -> Vec<[u8; 3]> {
    draw_sprites_rgba(ground, frames, sprites)
        .iter()
        .map(|&[r, g, b, _]| [r, g, b])
        .collect()
}

/// Like [`draw_sprites`], keeping the colour target's alpha.
fn draw_sprites_rgba(ground: Ground, frames: &[SpriteFrame], sprites: &[Sprite]) -> Vec<[u8; 4]> {
    draw_sprites_lit(ground, frames, sprites, None)
}

/// Like [`draw_sprites_rgba`], with `lighting` set first when given.
fn draw_sprites_lit(
    ground: Ground,
    frames: &[SpriteFrame],
    sprites: &[Sprite],
    lighting: Option<Lighting>,
) -> Vec<[u8; 4]> {
    draw_sprites_added(ground, frames, &[], sprites, lighting)
}

/// Like [`draw_sprites_lit`], with the frames of each batch of `added` uploaded after `frames`.
fn draw_sprites_added(
    ground: Ground,
    frames: &[SpriteFrame],
    added: &[&[SpriteFrame]],
    sprites: &[Sprite],
    lighting: Option<Lighting>,
) -> Vec<[u8; 4]> {
    let _guard = GPU.lock().unwrap();
    let Ctx { device, queue } = ctx();
    let mut terrain = TerrainRenderer::new(&device, FORMAT);
    terrain
        .set_tiles(&device, &queue, ground.pictures, &terrain_palette())
        .unwrap();
    terrain.set_cells(&device, ground.cells);
    let mut renderer = SpriteRenderer::new(&device, FORMAT);
    renderer
        .set_frames(&device, &queue, frames, &sprite_palettes())
        .unwrap();
    for batch in added {
        let before = renderer.frame_count();
        renderer.add_frames(&device, &queue, batch).unwrap();
        assert_eq!(renderer.frame_count(), before + batch.len());
    }
    renderer.set_sprites(&device, sprites);
    if let Some(lighting) = lighting {
        renderer.set_lighting(&queue, lighting);
    }
    let (pixels, _) = read_back_rgba(&device, &queue, |encoder, color, depth| {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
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
        terrain.draw(&queue, &mut pass, [SIZE, SIZE], NO_PAN, false);
        renderer.draw(&queue, &mut pass, [SIZE, SIZE], NO_PAN);
    });
    pixels
}

#[test]
fn of_two_sprites_on_one_row_the_later_is_on_top() {
    // Same ground row, so the same depth; the sprite further right sorts later and must win.
    let frames = [frame_of(10, TILE_INDEX), frame_of(10, EXTRA_INDEX)];
    let sprites = [body(1, [-4, -5], 0), body(0, [-6, -5], 0)];
    let pixels = draw_sprites(NO_GROUND, &frames, &sprites);
    assert_eq!(at(&pixels, CENTRE), EXTRA_COLOUR);
}

#[test]
fn frames_added_later_draw_like_those_uploaded_at_once() {
    let first = [
        frame_of(10, TILE_INDEX),
        lit_frame(10, EXTRA_INDEX, NORMAL_UP, 0),
    ];
    // Too large for the first atlases, flat and lit alike: both grow, twice.
    let second = [
        frame_of(1000, TILE_INDEX),
        lit_frame(1000, TILE_INDEX, NORMAL_UP, 0),
        frame_of(10, EXTRA_INDEX),
    ];
    let third = [
        frame_of(2000, TILE_INDEX),
        lit_frame(2000, TILE_INDEX, NORMAL_UP, 0),
        lit_frame(10, TILE_INDEX, NORMAL_UP, 0),
    ];
    let lit = |frame, top_left| Sprite {
        lit: true,
        ..body(frame, top_left, 0)
    };
    let sprites = [
        body(0, [-24, -24], 0),
        lit(1, [-8, -24]),
        body(4, [8, -24], 0),
        lit(7, [-24, 8]),
        // A frame with normals, drawn flat.
        body(1, [8, 8], 0),
    ];
    let all: Vec<SpriteFrame> = [&first[..], &second, &third].concat();
    let at_once = draw_sprites_lit(NO_GROUND, &all, &sprites, None);
    let added = draw_sprites_added(NO_GROUND, &first, &[&second, &third], &sprites, None);
    assert!(at_once == added);
    let drawn = |x: i32, y: i32| {
        let pixel = added[((32 + y) * SIZE as i32 + 32 + x) as usize];
        [pixel[0], pixel[1], pixel[2]]
    };
    assert_eq!(drawn(-20, -20), TILE_COLOUR);
    assert_eq!(drawn(-4, -20), EXTRA_COLOUR);
    assert_eq!(drawn(12, -20), EXTRA_COLOUR);
    assert_eq!(drawn(-20, 12), TILE_COLOUR);
    assert_eq!(drawn(12, 12), EXTRA_COLOUR);
}

#[test]
fn shadows_keep_the_target_opaque() {
    let cells = [cell(0, 0, CellLook::Colour([200, 100, 50]))];
    let ground = Ground {
        pictures: &[],
        cells: &cells,
    };
    let shadow = Sprite {
        shadow: true,
        ..body(0, [-5, -5], 0)
    };
    let pixels = draw_sprites_rgba(ground, &[frame_of(10, EXTRA_INDEX)], &[shadow]);
    let at_centre = pixels[(CENTRE.1 * SIZE + CENTRE.0) as usize];
    assert_eq!(at_centre[3], u8::MAX);
}

/// A `side`×`side` frame of one index.
fn frame_of(side: u32, index: u8) -> SpriteFrame {
    SpriteFrame {
        width: side,
        height: side,
        pixels: vec![index; (side * side) as usize],
        lit: None,
    }
}

fn body(frame: FrameId, top_left: [i32; 2], ground_row: i32) -> Sprite {
    Sprite {
        frame,
        top_left,
        ground_rows: [ground_row; 2],
        shadow: false,
        palette: 0,
        remap: None,
        floor: None,
        lit: false,
    }
}

/// Encoded straight up, as voxel-bake writes normals.
const NORMAL_UP: [u8; 3] = [128, 128, 255];

/// A `side`×`side` frame of one index whose pixels all face `normal` and sit `row` rows from
/// the sprite's ground row.
fn lit_frame(side: u32, index: u8, normal: [u8; 3], row: i16) -> SpriteFrame {
    let area = (side * side) as usize;
    SpriteFrame {
        lit: Some(LitPixels {
            normals: vec![normal; area],
            rows: vec![row; area],
        }),
        ..frame_of(side, index)
    }
}

/// Light from straight above: `ambient`, plus `diffuse` on surfaces facing up, no highlight.
fn overhead(ambient: f32, diffuse: f32) -> Lighting {
    Lighting {
        direction: [0.0, 0.0, 1.0],
        ambient,
        diffuse,
        specular: 0.0,
        shininess: 1.0,
    }
}

fn rgb(pixels: &[[u8; 4]], (x, y): (u32, u32)) -> [u8; 3] {
    let [r, g, b, _] = pixels[(y * SIZE + x) as usize];
    [r, g, b]
}

#[test]
fn lit_pixel_brightens_with_diffuse() {
    let lit = Sprite {
        lit: true,
        ..body(0, [-5, -5], 0)
    };
    let frames = [lit_frame(10, EXTRA_INDEX, NORMAL_UP, 0)];
    let dim = draw_sprites_lit(NO_GROUND, &frames, &[lit], Some(overhead(0.5, 0.0)));
    let full = draw_sprites_lit(NO_GROUND, &frames, &[lit], Some(overhead(0.5, 0.5)));
    let [r, g, _] = rgb(&dim, CENTRE);
    assert!(r.abs_diff(125) <= 2 && g.abs_diff(125) <= 2, "{r} {g}");
    assert_eq!(rgb(&full, CENTRE), EXTRA_COLOUR);
}

#[test]
fn highlight_brightens_past_the_palette_colour() {
    let lit = Sprite {
        lit: true,
        ..body(0, [-5, -5], 0)
    };
    let frames = [lit_frame(10, TILE_INDEX, NORMAL_UP, 0)];
    let lighting = Lighting {
        specular: 0.5,
        ..overhead(1.0, 0.0)
    };
    let [r, g, b] = rgb(
        &draw_sprites_lit(NO_GROUND, &frames, &[lit], Some(lighting)),
        CENTRE,
    );
    assert!(
        r > TILE_COLOUR[0] + 50 && b > TILE_COLOUR[2] + 50,
        "{r} {g} {b}"
    );
}

/// Towards the camera in the bake's world space: where `view_z` falls fastest.
fn towards_camera() -> [f32; 3] {
    let at = |p: [f32; 3]| voxel_bake::project(p, GAME_YAW, GAME_PITCH)[2];
    let gradient = [
        at([1.0, 0.0, 0.0]) - at([0.0; 3]),
        at([0.0, 1.0, 0.0]) - at([0.0; 3]),
        at([0.0, 0.0, 1.0]) - at([0.0; 3]),
    ];
    let length = gradient.iter().map(|v| v * v).sum::<f32>().sqrt();
    gradient.map(|v| -v / length)
}

#[test]
fn view_direction_points_at_the_camera() {
    let view = gfx::sprites::VIEW_DIRECTION;
    for (a, b) in view.iter().zip(towards_camera()) {
        assert!((a - b).abs() < 1e-4, "{view:?}");
    }
}

#[test]
fn highlight_is_brightest_on_a_surface_facing_light_and_camera() {
    // Light from the camera onto a surface facing it: the half vector is the normal, so the
    // highlight is full whatever its tightness.
    let facing_camera = towards_camera();
    let normal = facing_camera.map(|v| ((v + 1.0) * 127.5).round() as u8);
    let lit = Sprite {
        lit: true,
        ..body(0, [-5, -5], 0)
    };
    let frames = [lit_frame(10, TILE_INDEX, normal, 0)];
    let lighting = Lighting {
        direction: facing_camera,
        ambient: 0.0,
        diffuse: 0.0,
        specular: 1.0,
        shininess: 64.0,
    };
    let [r, g, b] = rgb(
        &draw_sprites_lit(NO_GROUND, &frames, &[lit], Some(lighting)),
        CENTRE,
    );
    assert!(r > 200 && g > 200 && b > 200, "{r} {g} {b}");
}

#[test]
fn lit_pixel_keeps_the_owner_colour() {
    let lit = Sprite {
        lit: true,
        remap: Some([0, 0, 255]),
        ..body(0, [-5, -5], 0)
    };
    let frames = [lit_frame(10, TEAM_INDEX, NORMAL_UP, 0)];
    let [r, g, b] = rgb(
        &draw_sprites_lit(NO_GROUND, &frames, &[lit], Some(overhead(1.0, 0.0))),
        CENTRE,
    );
    assert!(b > 150 && r < 20 && g < 20, "{r} {g} {b}");
}

#[test]
fn unlit_sprite_of_a_lit_frame_draws_its_palette_colour() {
    let frames = [lit_frame(10, EXTRA_INDEX, [128, 128, 0], 0)];
    let pixels = draw_sprites_lit(
        NO_GROUND,
        &frames,
        &[body(0, [-5, -5], 0)],
        Some(overhead(0.1, 0.0)),
    );
    assert_eq!(rgb(&pixels, CENTRE), EXTRA_COLOUR);
}

#[test]
fn lit_rows_move_a_pixel_in_front_of_nearer_ground() {
    // As in `nearer_terrain_hides_a_sprite`: cell (1, 1)'s ground, row 45, hides a sprite
    // standing on row 0, unless its pixels' rows bring them nearer.
    let pictures = [picture(60, 30, TILE_INDEX, 0)];
    let cells = [cell(1, 1, tile(0))];
    let ground = || Ground {
        pictures: &pictures,
        cells: &cells,
    };
    let lit = Sprite {
        lit: true,
        ..body(0, [-5, 20], 0)
    };
    let behind = [lit_frame(10, EXTRA_INDEX, NORMAL_UP, 0)];
    let pixels = draw_sprites_lit(ground(), &behind, &[lit], Some(overhead(1.0, 0.0)));
    assert_eq!(rgb(&pixels, (CENTRE.0, CENTRE.1 + 25)), TILE_COLOUR);
    let forward = [lit_frame(10, EXTRA_INDEX, NORMAL_UP, 60)];
    let pixels = draw_sprites_lit(ground(), &forward, &[lit], Some(overhead(1.0, 0.0)));
    assert_eq!(rgb(&pixels, (CENTRE.0, CENTRE.1 + 25)), EXTRA_COLOUR);
}

#[test]
fn sprite_lying_on_the_ground_is_not_cut_by_the_ground_in_front() {
    // Flat cell (0, 0) writes depth from each pixel's row, about 0 at the centre. The sprite
    // counts as standing 30 rows further back, so the ground there hides it, unless it lies on
    // the ground: then a pixel's depth is at least its own row, as the ground under it.
    let cells = [cell(0, 0, CellLook::Colour([200, 100, 50]))];
    let ground = || Ground {
        pictures: &[],
        cells: &cells,
    };
    let slack = gfx::sprites::SPRITE_DEPTH_SLACK;
    let standing = body(0, [-5, -5], -30 - slack);
    let pixels = draw_sprites(ground(), &[frame_of(10, EXTRA_INDEX)], &[standing]);
    assert_eq!(at(&pixels, CENTRE), [200, 100, 50]);
    let lying = Sprite {
        floor: Some(0),
        ..standing
    };
    let pixels = draw_sprites(ground(), &[frame_of(10, EXTRA_INDEX)], &[lying]);
    assert_eq!(at(&pixels, CENTRE), EXTRA_COLOUR);
}

#[test]
fn sprite_lying_on_a_tile_is_not_cut_by_its_z_rounding() {
    // A flat tile's z data puts its ground a few rows nearer than the pixel's own row (clear
    // tiles: up to 3). Cell (0, 0)'s diamond bottom is row 15; with z 12 the tile's depth at
    // the centre is row 3. A sprite lying on that ground must still show there.
    let pictures = [picture(60, 30, TILE_INDEX, 12)];
    let cells = [cell(0, 0, tile(0))];
    let ground = Ground {
        pictures: &pictures,
        cells: &cells,
    };
    let slack = gfx::sprites::SPRITE_DEPTH_SLACK;
    let lying = Sprite {
        floor: Some(0),
        ..body(0, [-5, -5], -30 - slack)
    };
    let pixels = draw_sprites(ground, &[frame_of(10, EXTRA_INDEX)], &[lying]);
    assert_eq!(at(&pixels, CENTRE), EXTRA_COLOUR);
}

#[test]
fn remapped_team_index_takes_the_owner_colour() {
    let owner = [0, 0, 255];
    let frames = [frame_of(10, TEAM_INDEX), frame_of(10, TILE_INDEX)];
    let remapped = |frame| Sprite {
        remap: Some(owner),
        ..body(frame, [-5, -5], 0)
    };
    let pixels = draw_sprites(NO_GROUND, &frames, &[remapped(0)]);
    let expected = gfx::sprites::remap_colour(TEAM_COLOUR, owner);
    let got = at(&pixels, CENTRE);
    assert!(
        got.iter().zip(expected).all(|(g, e)| g.abs_diff(e) <= 1),
        "{got:?} {expected:?}"
    );
    // Outside the range, and without a remap, the palette's colour stays.
    let pixels = draw_sprites(NO_GROUND, &frames, &[remapped(1)]);
    assert_eq!(at(&pixels, CENTRE), TILE_COLOUR);
    let pixels = draw_sprites(NO_GROUND, &frames, &[body(0, [-5, -5], 0)]);
    assert_eq!(at(&pixels, CENTRE), TEAM_COLOUR);
}

#[test]
fn sloped_sprite_is_cut_where_its_depth_crosses_the_ground() {
    // Flat cell (0, 0) writes depth from each pixel's row, about 0 at the centre. The sprite's
    // depth, slack included, runs from row −10 at its left edge to +10 at its right edge: behind
    // the ground on the left, in front of it on the right.
    let cells = [cell(0, 0, CellLook::Colour([200, 100, 50]))];
    let ground = Ground {
        pictures: &[],
        cells: &cells,
    };
    let frame = SpriteFrame {
        width: 40,
        height: 10,
        pixels: vec![EXTRA_INDEX; 400],
        lit: None,
    };
    let slack = gfx::sprites::SPRITE_DEPTH_SLACK;
    let sprite = Sprite {
        ground_rows: [-10 - slack, 10 - slack],
        ..body(0, [-20, -5], 0)
    };
    let pixels = draw_sprites(ground, &[frame], &[sprite]);
    assert_eq!(at(&pixels, (CENTRE.0 - 15, CENTRE.1)), [200, 100, 50]);
    assert_eq!(at(&pixels, (CENTRE.0 + 15, CENTRE.1)), EXTRA_COLOUR);
}

#[test]
fn sprite_pixels_use_the_palette() {
    let pixels = draw_sprites(
        NO_GROUND,
        &[frame_of(10, TILE_INDEX)],
        &[body(0, [-5, -5], 0)],
    );
    assert_eq!(at(&pixels, CENTRE), TILE_COLOUR);
    assert_eq!(at(&pixels, ABOVE_CELL), [0, 0, 0]);
}

#[test]
fn each_sprite_uses_its_own_palette() {
    // One frame drawn twice side by side, the right copy with the second palette.
    let right = Sprite {
        palette: 1,
        ..body(0, [0, -5], 0)
    };
    let sprites = [body(0, [-10, -5], 0), right];
    let pixels = draw_sprites(NO_GROUND, &[frame_of(10, TILE_INDEX)], &sprites);
    assert_eq!(at(&pixels, (CENTRE.0 - 5, CENTRE.1)), TILE_COLOUR);
    assert_eq!(at(&pixels, (CENTRE.0 + 5, CENTRE.1)), OTHER_TILE_COLOUR);
}

#[test]
fn sprite_with_an_unknown_palette_is_left_out() {
    let sprite = Sprite {
        palette: 2,
        ..body(0, [-5, -5], 0)
    };
    let pixels = draw_sprites(NO_GROUND, &[frame_of(10, TILE_INDEX)], &[sprite]);
    assert_eq!(at(&pixels, CENTRE), [0, 0, 0]);
}

#[test]
fn index_zero_in_a_sprite_is_transparent() {
    let mut frame = frame_of(10, TILE_INDEX);
    // The frame pixel under the screen centre.
    frame.pixels[5 * 10 + 5] = 0;
    let pixels = draw_sprites(NO_GROUND, &[frame], &[body(0, [-5, -5], 0)]);
    assert_eq!(at(&pixels, CENTRE), [0, 0, 0]);
    assert_eq!(at(&pixels, (CENTRE.0 - 2, CENTRE.1)), TILE_COLOUR);
}

#[test]
fn sprite_over_its_own_flat_cell_is_not_cut() {
    // The sprite stands on the centre of cell (0, 0) and hangs 10 rows below it, over the
    // nearer half of its own flat cell.
    let cells = [cell(0, 0, CellLook::Colour([200, 100, 50]))];
    let ground = Ground {
        pictures: &[],
        cells: &cells,
    };
    let pixels = draw_sprites(ground, &[frame_of(10, EXTRA_INDEX)], &[body(0, [-5, 0], 0)]);
    assert_eq!(at(&pixels, (CENTRE.0, CENTRE.1 + 8)), EXTRA_COLOUR);
}

#[test]
fn nearer_terrain_hides_a_sprite() {
    // Cell (1, 1) is centred 30 rows below the origin; with z 0 its ground is its diamond's
    // bottom, row 45, nearer than the sprite standing on row 0.
    let pictures = [picture(60, 30, TILE_INDEX, 0)];
    let cells = [cell(1, 1, tile(0))];
    let ground = Ground {
        pictures: &pictures,
        cells: &cells,
    };
    let pixels = draw_sprites(
        ground,
        &[frame_of(10, EXTRA_INDEX)],
        &[body(0, [-5, 20], 0)],
    );
    assert_eq!(at(&pixels, (CENTRE.0, CENTRE.1 + 25)), TILE_COLOUR);
}

#[test]
fn shadow_darkens_by_half_and_does_not_hide_bodies() {
    let cells = [cell(0, 0, CellLook::Colour([200, 100, 50]))];
    let ground = || Ground {
        pictures: &[],
        cells: &cells,
    };
    let shadow = Sprite {
        shadow: true,
        ..body(0, [-5, -5], 0)
    };
    let pixels = draw_sprites(ground(), &[frame_of(10, EXTRA_INDEX)], &[shadow]);
    let [r, g, b] = at(&pixels, CENTRE);
    assert!(
        r.abs_diff(100) <= 1 && g.abs_diff(50) <= 1 && b.abs_diff(25) <= 1,
        "{r} {g} {b}"
    );

    let frames = [frame_of(10, EXTRA_INDEX), frame_of(10, TILE_INDEX)];
    let pixels = draw_sprites(ground(), &frames, &[shadow, body(1, [-5, -5], 0)]);
    assert_eq!(at(&pixels, CENTRE), TILE_COLOUR);
}

/// A pass that clears its colour to `clear` and its depth.
fn begin<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    color: &wgpu::TextureView,
    depth: &wgpu::TextureView,
    clear: wgpu::Color,
) -> wgpu::RenderPass<'e> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: None,
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: color,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(clear),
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
    })
}

#[test]
fn a_label_is_white_with_a_black_outline_and_nothing_else() {
    let _guard = GPU.lock().unwrap();
    let Ctx { device, queue } = ctx();
    let atlas = GlyphAtlas::pixel_font();
    let mut labels = LabelRenderer::new(&device, FORMAT);
    labels.set_atlas(&device, &queue, &atlas);
    let label = Label {
        centre: [0.0, 0.0],
        text: "88".into(),
    };
    labels.set_labels(&device, &atlas, &[label]);
    let red = wgpu::Color::RED;
    let pixels = read_back(&device, &queue, |encoder, color, depth| {
        let mut pass = begin(encoder, color, depth, red);
        labels.draw(&queue, &mut pass, [SIZE, SIZE], [0.0, 0.0]);
    });
    // An 8 lights 13 of its 15 pixels.
    let is_white = |x: u32, y: u32| pixels[(y * SIZE + x) as usize] == [255; 3];
    assert_eq!(pixels.iter().filter(|p| **p == [255; 3]).count(), 26);
    for y in 1..SIZE - 1 {
        for x in 1..SIZE - 1 {
            let touches = (y - 1..=y + 1).any(|y| (x - 1..=x + 1).any(|x| is_white(x, y)));
            let expected = match (is_white(x, y), touches) {
                (true, _) => [255; 3],
                (false, true) => [0; 3],
                (false, false) => [255, 0, 0],
            };
            assert_eq!(pixels[(y * SIZE + x) as usize], expected, "{x} {y}");
        }
    }
}

#[test]
fn a_border_runs_around_its_rectangle_and_leaves_the_inside() {
    let _guard = GPU.lock().unwrap();
    let Ctx { device, queue } = ctx();
    let border = BorderRenderer::new(&device, FORMAT);
    let pixels = read_back(&device, &queue, |encoder, color, depth| {
        let mut pass = begin(encoder, color, depth, wgpu::Color::BLUE);
        // It reaches past the right edge of the target.
        let max = [SIZE as f32 + 9.0, 20.0];
        border.draw(&queue, &mut pass, [SIZE, SIZE], [10.0, 12.0], max);
    });
    for y in 0..SIZE {
        for x in 0..SIZE {
            let within = |margin: u32| x >= 10 - margin && (12 - margin..20 + margin).contains(&y);
            let is_border = within(BORDER_WIDTH) && !within(0);
            let expected = if is_border {
                BORDER_COLOUR
            } else {
                [0, 0, 255]
            };
            assert_eq!(pixels[(y * SIZE + x) as usize], expected, "{x} {y}");
        }
    }
}

#[test]
fn a_shrunk_scene_shows_the_average_of_its_pixels() {
    let _guard = GPU.lock().unwrap();
    let Ctx { device, queue } = ctx();
    let mut shrinker = Shrinker::new(&device, FORMAT);
    let mut labels = LabelRenderer::new(&device, FORMAT);
    let atlas = GlyphAtlas::pixel_font();
    labels.set_atlas(&device, &queue, &atlas);
    let label = Label {
        centre: [0.0, 0.0],
        text: "-".into(),
    };
    labels.set_labels(&device, &atlas, &[label]);
    let pixels = read_back(&device, &queue, |encoder, color, depth| {
        let (large, large_depth, size) = shrinker.target(&device, [SIZE, SIZE], 4);
        assert_eq!(size, [4 * SIZE; 2]);
        let mut pass = begin(encoder, large, large_depth, wgpu::Color::BLACK);
        labels.draw(&queue, &mut pass, size, [0.0, 0.0]);
        drop(pass);
        let mut pass = begin(encoder, color, depth, wgpu::Color::RED);
        shrinker.draw(&mut pass);
    });
    // The dash is 3 of the 16 pixels under one window pixel, or is parted between two.
    let sum: u32 = pixels.iter().map(|p| u32::from(p[0])).sum();
    assert!(sum.abs_diff(3 * 255 / 16) <= 1, "{sum}");
    assert!(pixels.iter().all(|&[r, g, b]| r == g && g == b));
}

#[test]
fn nearer_sprite_is_drawn_over_further_one() {
    let frames = [frame_of(10, TILE_INDEX), frame_of(10, EXTRA_INDEX)];
    // Given nearest first; the sprite standing on row 10 is nearer than the one on row 0.
    let sprites = [body(0, [-5, -5], 10), body(1, [-5, -5], 0)];
    let pixels = draw_sprites(NO_GROUND, &frames, &sprites);
    assert_eq!(at(&pixels, CENTRE), TILE_COLOUR);
}
