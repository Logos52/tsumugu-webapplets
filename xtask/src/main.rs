mod browser;
mod build;
mod comments;
mod fonts;
mod look;
mod packs;
mod site;
mod strokes;
mod thumbs;

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap_or(Path::new("."));
    let command = std::env::args().nth(1).unwrap_or_default();
    let result = match command.as_str() {
        "no-comments" => comments::no_comments(root),
        "packs" => packs::packs(root, &std::env::args().skip(2).collect::<Vec<_>>()),
        "strokes" => strokes::strokes(root),
        "build" => build::build(root, &std::env::args().skip(2).collect::<Vec<_>>()),
        "look" => look::look(root, &std::env::args().skip(2).collect::<Vec<_>>()),
        "thumbs" => thumbs::thumbs(root, &std::env::args().skip(2).collect::<Vec<_>>()),
        "site" => site::site(root, &std::env::args().skip(2).collect::<Vec<_>>()),
        "fonts" => fonts::fonts(root, &std::env::args().skip(2).collect::<Vec<_>>()),
        _ => Err("usage: cargo xtask <command>\n\n  no-comments  fail when a .rs file has a comment without an http:// or https:// URL\n  packs     merge the lexicon and check every pack (--stats adds counts)\n  strokes   build the stroke, radical and writing packs\n  fonts     cut the fonts down to the characters in use\n  build     build applets into dist/ (names to build some, --play to build fast)\n  look      replay an applet's recorded steps and take pictures\n  thumbs    take the small pictures for the README\n  site      write the gallery and the table of applets".to_string()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
