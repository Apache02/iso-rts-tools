//! The numbers of the cells, written on the map.

use gfx::labels::Label;
use gfx::terrain::cell_screen_center;
use mapfile::MapFile;

/// The `x,y` of cells at their centres, raised by their level, on a map shown `times` smaller.
/// The writing does not shrink with the map, so then only every `times`-th cell each way has one.
pub fn cell_labels(map: &MapFile, times: u32) -> Vec<Label> {
    let is_labelled = |number: i16| i32::from(number) % times as i32 == 0;
    map.cells
        .iter()
        .filter(|cell| is_labelled(cell.x) && is_labelled(cell.y))
        .map(|cell| Label {
            centre: cell_screen_center(cell.x.into(), cell.y.into(), cell.level.into())
                .map(|v| v as f32 / times as f32),
            text: format!("{},{}", cell.x, cell.y),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_game::map_text;

    fn labels(times: u32) -> Vec<Label> {
        let text = map_text("TEMPERATE", "", &[], &[]);
        cell_labels(&MapFile::parse(text.as_bytes()).unwrap(), times)
    }

    #[test]
    fn every_cell_has_its_number_at_its_centre() {
        let labels = labels(1);
        assert_eq!(labels.len(), 21);
        let raised = labels.iter().find(|label| label.text == "3,4").unwrap();
        assert_eq!(raised.centre, [-30.0, 105.0 - 30.0]);
    }

    #[test]
    fn a_shrunk_map_has_fewer_numbers() {
        let labels = labels(2);
        assert!(labels.iter().all(|label| {
            let mut parts = label.text.split(',').map(|n| n.parse::<i32>().unwrap());
            parts.all(|n| n % 2 == 0)
        }));
        let label = labels.iter().find(|label| label.text == "4,4").unwrap();
        assert_eq!(label.centre, [0.0, 60.0]);
    }
}
