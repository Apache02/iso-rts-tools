//! Loads maps with an installed game, without a window, and says what is missing:
//! `check_maps <game dir> <map>...`

use std::path::PathBuf;
use std::process::ExitCode;

use game_files::Places;
use map_view::Loader;

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1).map(PathBuf::from);
    let Some(game) = args.next() else {
        eprintln!("check_maps <game dir> <map>...");
        return ExitCode::FAILURE;
    };
    let mut loader = Loader::new(Places::new(Some(game)));
    let (mut maps, mut failed) = (0, 0);
    for path in args {
        maps += 1;
        match loader.load(&path) {
            Ok(map) if map.missing_cells == 0 && map.problems.is_empty() => {}
            Ok(map) => println!(
                "{}: {} cells, {} past the catalogue; {}",
                path.display(),
                map.missing_cells,
                map.past_catalogue,
                map.problems.join("; ")
            ),
            Err(message) => {
                failed += 1;
                println!("{message}");
            }
        }
    }
    println!("{maps} maps, {failed} failed");
    if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
