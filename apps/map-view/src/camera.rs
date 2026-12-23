//! Where the view looks: a pan offset in pixels, kept inside a part of the map.

use gfx::terrain::{CELL_HEIGHT, CELL_WIDTH, LEVEL_HEIGHT, cell_screen_center, snap_pan};
use mapfile::{IsoCell, MapFile};

/// How fast the arrow keys pan, in window pixels per second.
pub const PAN_SPEED: f32 = 900.0;

/// How far, in game pixels, the cursor may move with the right button down before the view scrolls.
const SCROLL_TOLERANCE: f32 = 4.0;
/// Right-button scrolling speed, in game pixels per second for each pixel beyond the tolerance.
const SCROLL_SPEED_PER_PIXEL: f32 = 6.0;
/// The fastest right-button scrolling, in game pixels per second.
const MAX_SCROLL_SPEED: f32 = 2400.0;

/// How many window pixels a side of a game pixel may take. Below 1 they halve, so that a window
/// pixel always covers whole game pixels.
const SCALES: [f32; 10] = [0.25, 0.5, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0];

/// The smallest window, in game pixels, the first view of a map shows: the game looks right
/// at 1024×768.
const FIRST_VIEW: [u32; 2] = [1024, 768];

/// How far the playable area reaches left of its corner cells' centres, and below them, as
/// WorldAlteringEditor draws `LocalSize`.
const PLAYABLE_LEFT_MARGIN: i32 = CELL_WIDTH / 2;
const PLAYABLE_BOTTOM_MARGIN: i32 = CELL_HEIGHT * 3 / 2;

/// How many window pixels draw one game pixel at first: the largest whole number that still
/// shows at least `FIRST_VIEW`, and never less than 1.
pub fn first_scale(window: [u32; 2]) -> f32 {
    let whole = (window[0] / FIRST_VIEW[0]).min(window[1] / FIRST_VIEW[1]);
    (whole as f32).clamp(1.0, SCALES[SCALES.len() - 1])
}

/// The scale `steps` further in than `scale`, or out when below 0.
pub fn zoomed(scale: f32, steps: i32) -> f32 {
    let at = SCALES.partition_point(|&one| one < scale);
    SCALES[at
        .saturating_add_signed(steps as isize)
        .min(SCALES.len() - 1)]
}

/// The size of a window in whole game pixels.
pub fn view_size(window: [u32; 2], scale: f32) -> [u32; 2] {
    window.map(|side| ((side as f32 / scale) as u32).max(1))
}

/// Whole wheel notches in `amount` plus what was left over in `rest`, keeping the new
/// remainder; `per_notch` is how much of `amount` makes one notch. No movement makes no notch.
pub fn wheel_notches(rest: &mut f32, amount: f32, per_notch: f32) -> i32 {
    *rest += amount;
    let notches = (*rest / per_notch).trunc();
    *rest -= notches * per_notch;
    notches as i32
}

/// How fast the view moves while the right button is held, in game pixels per second: towards the
/// cursor, faster the further it is (`offset`, in game pixels) from where the button went down.
pub fn scroll_velocity(offset: [f32; 2]) -> [f32; 2] {
    let distance = offset[0].hypot(offset[1]);
    if distance <= SCROLL_TOLERANCE {
        return [0.0, 0.0];
    }
    let speed = ((distance - SCROLL_TOLERANCE) * SCROLL_SPEED_PER_PIXEL).min(MAX_SCROLL_SPEED);
    offset.map(|v| v / distance * speed)
}

/// The pan after the scale changes from `old_scale` to `new_scale` that keeps the world point
/// under `cursor` (window pixels) where it is.
pub fn zoom_pan(
    cursor: [f32; 2],
    window: [u32; 2],
    old_scale: f32,
    new_scale: f32,
    pan: [f32; 2],
) -> [f32; 2] {
    std::array::from_fn(|axis| {
        let offset = |scale: f32| {
            let view = view_size(window, scale)[axis] as f32;
            cursor[axis] / scale - view / 2.0
        };
        // The world point is `offset - pan`, the same before and after.
        offset(new_scale) - offset(old_scale) + pan[axis]
    })
}

/// The world point shown at `screen`, both in game pixels, in a view of this size and pan: the
/// map is drawn with its origin on a whole pixel.
pub fn to_scene(size: [u32; 2], pan: [f32; 2], screen: [f32; 2]) -> [f32; 2] {
    let snapped = snap_pan(size, pan);
    std::array::from_fn(|axis| screen[axis] - size[axis] as f32 / 2.0 - snapped[axis])
}

/// Where a window drawn at `scale` shows a world point, in window pixels.
pub fn to_window(window: [u32; 2], scale: f32, pan: [f32; 2], world: [f32; 2]) -> [f32; 2] {
    let size = view_size(window, scale);
    let snapped = snap_pan(size, pan);
    std::array::from_fn(|axis| (size[axis] as f32 / 2.0 + snapped[axis] + world[axis]) * scale)
}

/// The cell drawn at a world point: of those whose diamond, raised by its level, holds the point,
/// the nearest to the viewer.
pub fn cell_at(map: &MapFile, scene: [f32; 2]) -> Option<&IsoCell> {
    (0..=u8::MAX)
        .filter_map(|level| {
            // The cell of the flat ground this point would be on, were it not raised.
            let ground = scene[1] + (i32::from(level) * LEVEL_HEIGHT) as f32;
            let across = scene[0] / CELL_WIDTH as f32;
            let down = ground / CELL_HEIGHT as f32;
            let [x, y] = [down + across, down - across].map(|v| v.round() as i16);
            map.cell(x, y).filter(|cell| cell.level == level)
        })
        .max_by_key(|cell| i32::from(cell.x) + i32::from(cell.y))
}

/// A rectangle of the map, in pixels from the world origin.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub min: [f32; 2],
    pub max: [f32; 2],
}

/// The playable area between its top-left and bottom-right ground cells
/// ([`MapFile::local_corners`]).
pub fn playable_bounds([top_left, bottom_right]: [[i32; 2]; 2]) -> Bounds {
    let [left, top] = cell_screen_center(top_left[0], top_left[1], 0);
    let [right, bottom] = cell_screen_center(bottom_right[0], bottom_right[1], 0);
    Bounds {
        min: [(left - PLAYABLE_LEFT_MARGIN) as f32, top as f32],
        max: [right as f32, (bottom + PLAYABLE_BOTTOM_MARGIN) as f32],
    }
}

impl Bounds {
    /// The rectangle around the centres of ground cells `[x, y]`; empty input gives the origin.
    pub fn around_cells(cells: impl IntoIterator<Item = [i32; 2]>) -> Bounds {
        let mut bounds: Option<Bounds> = None;
        for [x, y] in cells {
            let [sx, sy] = cell_screen_center(x, y, 0).map(|v| v as f32);
            let b = bounds.get_or_insert(Bounds {
                min: [sx, sy],
                max: [sx, sy],
            });
            b.min = [b.min[0].min(sx), b.min[1].min(sy)];
            b.max = [b.max[0].max(sx), b.max[1].max(sy)];
        }
        bounds.unwrap_or(Bounds {
            min: [0.0, 0.0],
            max: [0.0, 0.0],
        })
    }

    fn centre(&self, axis: usize) -> f32 {
        (self.min[axis] + self.max[axis]) / 2.0
    }
}

/// The view's pan: how far the world origin sits from the view's centre, in game pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub pan: [f32; 2],
}

impl Camera {
    /// A camera looking at the middle of `bounds`.
    pub fn centred_on(bounds: Bounds) -> Camera {
        Camera {
            pan: [-bounds.centre(0), -bounds.centre(1)],
        }
    }

    /// Moves the view by `delta` pixels.
    pub fn pan_by(&mut self, delta: [f32; 2]) {
        self.pan[0] += delta[0];
        self.pan[1] += delta[1];
    }

    /// Moves the centre of the view back inside `bounds`.
    pub fn clamp(&mut self, bounds: Bounds) {
        for (axis, pan) in self.pan.iter_mut().enumerate() {
            *pan = -(-*pan).clamp(bounds.min[axis], bounds.max[axis]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_game::map_text;

    const BOUNDS: Bounds = Bounds {
        min: [-100.0, 0.0],
        max: [300.0, 200.0],
    };

    #[test]
    fn wheel_ignores_horizontal_and_adds_up_fractions() {
        let mut rest = 0.0;
        assert_eq!(wheel_notches(&mut rest, 0.0, 1.0), 0);
        assert_eq!(wheel_notches(&mut rest, -1.0, 1.0), -1);
        // A high-resolution wheel sends eighths of a notch.
        let steps: i32 = (0..8).map(|_| wheel_notches(&mut rest, 0.125, 1.0)).sum();
        assert_eq!(steps, 1);
        assert_eq!(wheel_notches(&mut rest, 120.0, 50.0), 2);
        assert_eq!(wheel_notches(&mut rest, 30.0, 50.0), 1);
    }

    #[test]
    fn scrolling_goes_towards_the_cursor() {
        assert_eq!(scroll_velocity([0.0, 0.0]), [0.0, 0.0]);
        assert_eq!(scroll_velocity([4.0, 0.0]), [0.0, 0.0], "still a click");
        assert_eq!(scroll_velocity([14.0, 0.0]), [60.0, 0.0]);
        assert_eq!(scroll_velocity([0.0, -24.0]), [0.0, -120.0]);
        assert_eq!(scroll_velocity([0.0, 5000.0]), [0.0, MAX_SCROLL_SPEED]);
    }

    #[test]
    fn first_scale_keeps_at_least_1024_by_768() {
        assert_eq!(first_scale([800, 600]), 1.0);
        assert_eq!(first_scale([1920, 1080]), 1.0);
        assert_eq!(first_scale([3840, 2160]), 2.0);
        assert_eq!(first_scale([5120, 2880]), 3.0);
        assert_eq!(first_scale([20480, 14400]), 8.0);
    }

    #[test]
    fn zooming_out_goes_down_to_a_quarter() {
        assert_eq!(zoomed(2.0, 1), 3.0);
        assert_eq!(zoomed(2.0, -1), 1.0);
        assert_eq!(zoomed(1.0, -1), 0.5);
        assert_eq!(zoomed(0.5, -1), 0.25);
        assert_eq!(zoomed(0.25, -1), 0.25);
        assert_eq!(zoomed(0.25, 3), 2.0);
        assert_eq!(zoomed(7.0, i32::MAX), 8.0);
    }

    #[test]
    fn a_view_is_whole_game_pixels() {
        assert_eq!(view_size([1101, 700], 2.0), [550, 350]);
        assert_eq!(view_size([1101, 700], 0.25), [4404, 2800]);
        assert_eq!(view_size([0, 0], 8.0), [1, 1]);
    }

    /// The world point under a window position.
    fn world_under(cursor: [f32; 2], window: [u32; 2], scale: f32, pan: [f32; 2]) -> [f32; 2] {
        std::array::from_fn(|axis| {
            let view = (window[axis] as f32 / scale).floor();
            cursor[axis] / scale - view / 2.0 - pan[axis]
        })
    }

    #[test]
    fn zoom_pan_keeps_cursor_point() {
        let window = [1920, 1080];
        let pan = [-250.0, 75.5];
        for cursor in [[960.0, 540.0], [0.0, 0.0], [1919.0, 1079.0], [301.0, 77.0]] {
            for (from, to) in [(1.0, 2.0), (2.0, 1.0), (1.0, 3.0), (1.0, 0.25), (0.25, 0.5)] {
                let before = world_under(cursor, window, from, pan);
                let moved = zoom_pan(cursor, window, from, to, pan);
                let after = world_under(cursor, window, to, moved);
                for axis in 0..2 {
                    assert!(
                        (before[axis] - after[axis]).abs() < 1e-3,
                        "{cursor:?} {from}→{to}"
                    );
                }
            }
        }
    }

    #[test]
    fn playable_bounds_reach_left_and_down() {
        // The corner cells of `LocalSize=2,3,6,5` on a map of `Size=0,0,12,12`, whose centres
        // are (-210, 285) and (120, 420).
        let bounds = playable_bounds([[6, 13], [16, 12]]);
        assert_eq!(bounds.min, [-240.0, 285.0]);
        assert_eq!(bounds.max, [120.0, 465.0]);
    }

    #[test]
    fn bounds_around_cells_span_their_centres() {
        let bounds = Bounds::around_cells([[1, 1], [3, 1], [2, 4]]);
        assert_eq!(bounds.min, [-60.0, 30.0]);
        assert_eq!(bounds.max, [60.0, 90.0]);
    }

    #[test]
    fn to_scene_counts_from_the_snapped_origin() {
        let (size, pan) = ([1024, 768], [-250.3, 75.6]);
        let snapped = snap_pan(size, pan);
        let origin = [512.0 + snapped[0], 384.0 + snapped[1]];
        assert_eq!(origin, origin.map(f32::round));
        assert_eq!(to_scene(size, pan, origin), [0.0, 0.0]);
        let point = [origin[0] + 17.0, origin[1] - 3.0];
        assert_eq!(to_scene(size, pan, point), [17.0, -3.0]);
    }

    #[test]
    fn to_window_is_where_a_world_point_is_drawn() {
        let (window, pan, world) = ([1101, 700], [-250.3, 75.6], [17.0, -3.0]);
        for scale in [0.25, 0.5, 1.0, 3.0] {
            let at = to_window(window, scale, pan, world);
            let screen = at.map(|v| v / scale);
            let back = to_scene(view_size(window, scale), pan, screen);
            for axis in 0..2 {
                assert!((back[axis] - world[axis]).abs() < 1e-2, "{scale}: {back:?}");
            }
        }
    }

    #[test]
    fn clamp_keeps_the_centre_of_the_view_inside() {
        let mut camera = Camera {
            pan: [500.0, -900.0],
        };
        camera.clamp(BOUNDS);
        assert_eq!(camera.pan, [100.0, -200.0]);
        camera.clamp(BOUNDS);
        assert_eq!(camera.pan, [100.0, -200.0]);
    }

    #[test]
    fn centred_on_bounds() {
        assert_eq!(Camera::centred_on(BOUNDS).pan, [-100.0, -100.0]);
    }

    #[test]
    fn pan_by_adds() {
        let mut camera = Camera::centred_on(BOUNDS);
        camera.pan_by([10.0, -5.0]);
        camera.pan_by([10.0, -5.0]);
        assert_eq!(camera.pan, [-80.0, -110.0]);
    }

    /// A map whose cell (4, 5) is raised by two levels, over the flat ground behind it.
    fn hill() -> MapFile {
        let text = map_text("TEMPERATE", "", &[], &[(3, 4, 0, 0), (4, 5, 0, 2)]);
        MapFile::parse(text.as_bytes()).unwrap()
    }

    fn picked(map: &MapFile, scene: [i32; 2]) -> Option<[i16; 2]> {
        cell_at(map, scene.map(|v| v as f32)).map(|cell| [cell.x, cell.y])
    }

    #[test]
    fn the_cell_under_a_point_counts_its_level() {
        let map = hill();
        // Raised by 30 pixels, (4, 5) covers (3, 4) exactly.
        assert_eq!(
            cell_screen_center(4, 5, 2),
            cell_screen_center(3, 4, 0),
            "one covers the other"
        );
        assert_eq!(picked(&map, cell_screen_center(4, 5, 2)), Some([4, 5]));
        // Where it would lie at level 0 is a hole behind its raised diamond.
        assert_eq!(picked(&map, cell_screen_center(4, 5, 0)), None);
    }

    #[test]
    fn a_point_near_a_corner_belongs_to_its_diamond() {
        let map = hill();
        let [x, y] = cell_screen_center(4, 3, 0);
        assert_eq!(picked(&map, [x + 28, y]), Some([4, 3]));
        assert_eq!(picked(&map, [x, y - 14]), Some([4, 3]));
        assert_eq!(picked(&map, [x + 9000, y]), None);
    }
}
