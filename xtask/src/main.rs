//! Commands that build and check the repository: `cargo xtask <command>`.

mod browser;
mod build;
mod check;
mod fonts;
mod packs;
mod strokes;

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap_or(Path::new("."));
    let command = std::env::args().nth(1).unwrap_or_default();
    let result = match command.as_str() {
        "packs" => packs::packs(root, &std::env::args().skip(2).collect::<Vec<_>>()),
        "strokes" => strokes::strokes(root),
        "build" => build::build(root, &std::env::args().skip(2).collect::<Vec<_>>()),
        "check" => check::check(root, &std::env::args().skip(2).collect::<Vec<_>>()),
        "fonts" => fonts::fonts(root, &std::env::args().skip(2).collect::<Vec<_>>()),
        _ => Err("usage: cargo xtask <command>\n\n  packs     merge the lexicon and check every pack (--stats adds counts)\n  strokes   build the stroke, radical and writing packs\n  fonts     cut the fonts down to the characters in use\n  build     build applets into dist/ (names to build some, --play to build fast)\n  check     repeat the recorded session of each applet in a browser and look for faults (--help lists its options)".to_string()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
