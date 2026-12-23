//! Packs tile pictures into one square texture.

/// The pictures do not fit into the atlas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AtlasFull;

/// Shelf packing: places each size left to right in rows as tall as their tallest picture.
/// Returns the top-left corner of each size inside a `side`×`side` square.
pub fn pack(sizes: &[[u32; 2]], side: u32) -> Result<Vec<[u32; 2]>, AtlasFull> {
    let mut corners = Vec::with_capacity(sizes.len());
    let (mut x, mut y, mut shelf) = (0u32, 0u32, 0u32);
    for &[width, height] in sizes {
        if width > side {
            return Err(AtlasFull);
        }
        if x + width > side {
            x = 0;
            y += shelf;
            shelf = 0;
        }
        if y + height > side {
            return Err(AtlasFull);
        }
        corners.push([x, y]);
        x += width;
        shelf = shelf.max(height);
    }
    Ok(corners)
}

/// The smallest atlas side tried; it doubles until the pictures fit.
pub const MIN_ATLAS_SIDE: u32 = 1024;

/// Packs into the smallest square side from [`MIN_ATLAS_SIDE`], doubling up to `max_side`, that
/// fits every size. Returns the side and the corners.
pub fn pack_growing(sizes: &[[u32; 2]], max_side: u32) -> Result<(u32, Vec<[u32; 2]>), AtlasFull> {
    let mut side = MIN_ATLAS_SIDE.min(max_side);
    loop {
        match pack(sizes, side) {
            Ok(corners) => return Ok((side, corners)),
            Err(AtlasFull) if side < max_side => side = side.saturating_mul(2).min(max_side),
            Err(full) => return Err(full),
        }
    }
}

/// A rectangle of an atlas filled shelf by shelf.
#[derive(Debug, Clone)]
struct Area {
    corner: [u32; 2],
    size: [u32; 2],
    /// Where the next picture goes, from the corner.
    next: [u32; 2],
    /// The height of the shelf being filled.
    shelf: u32,
}

impl Area {
    fn new(corner: [u32; 2], size: [u32; 2]) -> Area {
        Area {
            corner,
            size,
            next: [0, 0],
            shelf: 0,
        }
    }

    /// Takes room for a picture; `None`, with nothing taken, when there is none.
    fn place(&mut self, [width, height]: [u32; 2]) -> Option<[u32; 2]> {
        let [mut x, mut y] = self.next;
        let mut shelf = self.shelf;
        if x + width > self.size[0] {
            (x, y, shelf) = (0, y + shelf, 0);
        }
        if width > self.size[0] || y + height > self.size[1] {
            return None;
        }
        self.next = [x + width, y];
        self.shelf = shelf.max(height);
        Some([self.corner[0] + x, self.corner[1] + y])
    }
}

/// The packing of a square atlas that pictures are added to: it doubles its side when it is
/// full, and nothing placed ever moves.
#[derive(Debug, Clone)]
pub struct GrowingPack {
    side: u32,
    max_side: u32,
    areas: Vec<Area>,
    empty: bool,
}

impl GrowingPack {
    /// An empty atlas that may grow to `max_side`.
    pub fn new(max_side: u32) -> GrowingPack {
        let side = MIN_ATLAS_SIDE.min(max_side);
        GrowingPack {
            side,
            max_side,
            areas: vec![Area::new([0, 0], [side; 2])],
            empty: true,
        }
    }

    pub fn side(&self) -> u32 {
        self.side
    }

    /// Places every size, the tallest first so that little is wasted; their corners in the order
    /// given. On an error some may have been placed.
    pub fn place_all(&mut self, sizes: &[[u32; 2]]) -> Result<Vec<[u32; 2]>, AtlasFull> {
        if self.empty && !sizes.is_empty() {
            self.start_for(sizes);
        }
        let mut order: Vec<usize> = (0..sizes.len()).collect();
        order.sort_by_key(|&index| std::cmp::Reverse(sizes[index][1]));
        let mut corners = vec![[0, 0]; sizes.len()];
        for index in order {
            corners[index] = self.place(sizes[index])?;
        }
        Ok(corners)
    }

    /// Begins with a side whose square is as large as all of `sizes`, so that they share one
    /// area.
    fn start_for(&mut self, sizes: &[[u32; 2]]) {
        let pixels = |&[width, height]: &[u32; 2]| u64::from(width) * u64::from(height);
        let wanted: u64 = sizes.iter().map(pixels).sum();
        while u64::from(self.side).pow(2) < wanted && self.side < self.max_side {
            self.side = self.side.saturating_mul(2).min(self.max_side);
        }
        self.areas = vec![Area::new([0, 0], [self.side; 2])];
        self.empty = false;
    }

    fn place(&mut self, size: [u32; 2]) -> Result<[u32; 2], AtlasFull> {
        loop {
            if let Some(corner) = self.areas.iter_mut().find_map(|area| area.place(size)) {
                return Ok(corner);
            }
            if self.side >= self.max_side {
                return Err(AtlasFull);
            }
            // The new room: right of the old square, and below both.
            let old = self.side;
            self.side = old.saturating_mul(2).min(self.max_side);
            let more = self.side - old;
            self.areas.push(Area::new([old, 0], [more, old]));
            self.areas.push(Area::new([0, old], [self.side, more]));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether no two of the placed rectangles share a pixel and all lie inside `side`.
    fn apart(sizes: &[[u32; 2]], corners: &[[u32; 2]], side: u32) -> bool {
        let rect = |i: usize| (corners[i], sizes[i]);
        (0..sizes.len()).all(|a| {
            let ([ax, ay], [aw, ah]) = rect(a);
            ax + aw <= side
                && ay + ah <= side
                && (0..a).all(|b| {
                    let ([bx, by], [bw, bh]) = rect(b);
                    ax + aw <= bx || bx + bw <= ax || ay + ah <= by || by + bh <= ay
                })
        })
    }

    #[test]
    fn a_growing_pack_keeps_what_it_placed_and_fills_the_new_room() {
        let mut pack = GrowingPack::new(8192);
        let mut sizes = Vec::new();
        let mut corners = Vec::new();
        let mut sides = Vec::new();
        for batch in 0..40u32 {
            let added: Vec<[u32; 2]> = (0..20)
                .map(|i| {
                    [
                        30 + (batch * 37 + i * 11) % 170,
                        20 + (batch * 13 + i * 29) % 140,
                    ]
                })
                .collect();
            corners.extend(pack.place_all(&added).unwrap());
            sizes.extend(added);
            sides.push(pack.side());
        }
        assert_eq!((sides[0], sides[39]), (1024, 4096));
        assert!(sides.is_sorted());
        assert!(apart(&sizes, &corners, pack.side()));
    }

    #[test]
    fn a_first_batch_gets_a_side_for_all_of_it() {
        let mut pack = GrowingPack::new(8192);
        let sizes = vec![[256, 128]; 120];
        let corners = pack.place_all(&sizes).unwrap();
        assert_eq!(pack.side(), 2048);
        assert!(apart(&sizes, &corners, 2048));
    }

    #[test]
    fn a_growing_pack_stops_at_its_largest_side() {
        let mut pack = GrowingPack::new(2048);
        assert!(pack.place_all(&[[1500, 1000]]).is_ok());
        assert_eq!(pack.place_all(&[[1500, 1500]]), Err(AtlasFull));
        assert_eq!(
            GrowingPack::new(2048).place_all(&[[2049, 1]]),
            Err(AtlasFull)
        );
        assert_eq!(GrowingPack::new(64).place_all(&[[0, 0]]), Ok(vec![[0, 0]]));
    }

    #[test]
    fn growing_pack_doubles_until_it_fits() {
        let (side, _) = pack_growing(&[[1500, 10]], 8192).unwrap();
        assert_eq!(side, 2048);
        assert_eq!(pack_growing(&[[1500, 10]], 1000), Err(AtlasFull));
    }

    #[test]
    fn pack_places_shelves_left_to_right_then_down() {
        let corners = pack(&[[60, 30], [60, 30], [60, 30]], 128).unwrap();
        assert_eq!(corners, vec![[0, 0], [60, 0], [0, 30]]);
    }

    #[test]
    fn shelf_is_as_tall_as_its_tallest_picture() {
        let corners = pack(&[[60, 10], [60, 40], [60, 5]], 128).unwrap();
        assert_eq!(corners, vec![[0, 0], [60, 0], [0, 40]]);
    }

    #[test]
    fn pack_reports_full() {
        assert_eq!(pack(&[[129, 1]], 128), Err(AtlasFull));
        assert_eq!(pack(&[[128, 100], [128, 29]], 128), Err(AtlasFull));
    }

    #[test]
    fn empty_pictures_take_no_room() {
        assert_eq!(pack(&[], 1), Ok(vec![]));
        assert_eq!(pack(&[[0, 0]], 1), Ok(vec![[0, 0]]));
    }
}
