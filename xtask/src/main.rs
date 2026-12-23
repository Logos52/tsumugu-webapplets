mod browser;
mod build;
mod check;
mod comments;
#[cfg(feature = "fonts")]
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
    let args = std::env::args().skip(2).collect::<Vec<_>>();
    let result = match command.as_str() {
        "no-comments" => comments::no_comments(root),
        "packs" => packs::packs(root, &args),
        "strokes" => strokes::strokes(root),
        "build" => build::build(root, &args),
        "check" => check::check(root, &args),
        "look" => look::look(root, &args),
        "thumbs" => thumbs::thumbs(root, &args),
        "site" => site::site(root, &args),
        "fonts" => fonts(root, &args),
        _ => Err("usage: cargo xtask <command>\n\n  no-comments  fail when a .rs file has a comment without an http:// or https:// URL\n  packs     merge the lexicon and check every pack (--stats adds counts)\n  strokes   build the stroke, radical and writing packs\n  fonts     cut the fonts down to the characters in use\n  build     build applets into dist/ (names to build some, --play to build fast)\n  check     test built applets in a browser: mouse, finger, keyboard, screens, offline, reload\n  look      replay an applet's recorded steps and take pictures\n  thumbs    take the small pictures for the README\n  site      write the gallery and the table of applets".to_string()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn fonts(root: &Path, args: &[String]) -> Result<(), String> {
    #[cfg(feature = "fonts")]
    {
        fonts::fonts(root, args)
    }
    #[cfg(not(feature = "fonts"))]
    {
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let mut cmd = std::process::Command::new(cargo);
        cmd.current_dir(root).args(["run", "--quiet", "--package", "xtask", "--features", "fonts", "--", "fonts"]);
        cmd.args(args);
        let status = cmd.status().map_err(|e| format!("cargo xtask fonts could not be started: {e}"))?;
        if status.success() { Ok(()) } else { Err("cargo xtask fonts failed".into()) }
    }
}
