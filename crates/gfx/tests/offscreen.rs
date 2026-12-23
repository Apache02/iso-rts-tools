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
const RED: [u8; 3] = [255, 0, 0];

/// Creating Vulkan devices from several threads at once segfaults in the driver.
static GPU: Mutex<()> = Mutex::new(());

fn frame(side: u32, index: u8, normal: [u8; 3], depth: f32) -> Frame {
    let area = (side * side) as usize;
    Frame {
        width: side,
        height: side,
        origin: [side as i32 / 2, side as i32 / 2],
        color: vec![index; area],
        normal: vec![normal; area],
        depth: vec![depth; area],
    }
}

fn scene(team_color: Option<[u8; 3]>) -> Scene {
    Scene {
        view: View {
            yaw: GAME_YAW,
            pitch: GAME_PITCH,
            facing: 0,
            pixels_per_voxel: 2,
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

/// Draws the frame into a `SIZE`×`SIZE` colour target with depth and returns its pixels.
fn render(palette: &palette::Palette, frame: &Frame, scene: &Scene) -> Vec<[u8; 3]> {
    let _guard = GPU.lock().unwrap();
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter =
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
            .unwrap_or_else(|_| panic!("no wgpu adapter"));
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap();
    let mut renderer = Renderer::new(&device, FORMAT);
    renderer.set_palette(&queue, palette);
    renderer.set_frame(&device, &queue, frame);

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
    let depth = target(DEPTH_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT);
    let row = SIZE * 4;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (row * SIZE) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    renderer.draw(
        &device,
        &queue,
        &mut encoder,
        &color.create_view(&Default::default()),
        &depth.create_view(&Default::default()),
        scene,
    );
    encoder.copy_texture_to_buffer(
        color.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: None,
            },
        },
        extent,
    );
    queue.submit([encoder.finish()]);
    buffer.map_async(wgpu::MapMode::Read, .., |result| result.unwrap());
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let pixels = buffer.get_mapped_range(..).unwrap();
    pixels
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&[r, g, b, _]| [r, g, b])
        .collect()
}

fn at(pixels: &[[u8; 3]], (x, y): (u32, u32)) -> [u8; 3] {
    pixels[(y * SIZE + x) as usize]
}

fn non_red(pixels: &[[u8; 3]]) -> usize {
    pixels.iter().filter(|p| **p != RED).count()
}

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
    };
    let pixels = render(&palette_with(&[]), &empty, &scene(None));
    assert_eq!(at(&pixels, OFF_GRID), BACKGROUND);
}
