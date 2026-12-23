use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use game_files::Places;

/// Shows a map of Red Alert 2 or Yuri's Revenge with the art of the installed game.
///
/// The game's folder comes from --game-dir, else from [Paths] GameDir in the VERA.INI of the
/// working directory or of vera20k's settings folder.
#[derive(Parser)]
#[command(version)]
struct Cli {
    /// Map file: .map, .mpr, .yrm, or packed .mmx or .yro. Without one the window waits for a
    /// file to be dropped on it.
    file: Option<PathBuf>,
    /// The folder of the installed game.
    #[arg(long, value_name = "DIR")]
    game_dir: Option<PathBuf>,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match map_view::run(cli.file, Places::new(cli.game_dir)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn cli_defaults() {
        let cli = Cli::try_parse_from(["map-view", "a.map"]).unwrap();
        assert_eq!(cli.file.as_deref(), Some(Path::new("a.map")));
        assert_eq!(cli.game_dir, None);
        let bare = Cli::try_parse_from(["map-view"]).unwrap();
        assert_eq!(bare.file, None);
    }

    #[test]
    fn cli_takes_a_game_folder() {
        let cli = Cli::try_parse_from(["map-view", "a.map", "--game-dir", "/g/ra2"]).unwrap();
        assert_eq!(cli.game_dir.as_deref(), Some(Path::new("/g/ra2")));
    }
}
