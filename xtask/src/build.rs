//! Builds applets and puts them in `dist/`: `cargo xtask build [applet …] [--play]`.
//!
//! Each applet is packaged by wasm-pack into one `.wasm` file and one loader, then made
//! smaller by wasm-opt. `--play` skips the slow steps, for working on an applet.

use crate::site::{Entry, catalog};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// An applet crate in `applets/`.
#[derive(Clone, Debug)]
pub struct Crate {
    /// Number in the catalogue.
    pub no: u32,
    pub slug: String,
    pub dir: PathBuf,
    /// Name of the crate, such as `a060-sentence-unjumble`.
    pub name: String,
}

pub fn crates(root: &Path) -> Result<Vec<Crate>, String> {
    let dir = root.join("applets");
    let mut all = Vec::new();
    for e in fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let parts = name.strip_prefix('a').and_then(|n| n.split_once('-')).and_then(|(n, s)| Some((n.parse().ok()?, s.to_string())));
        if let Some((no, slug)) = parts
            && e.path().join("Cargo.toml").exists()
        {
            all.push(Crate { no, slug, dir: e.path(), name });
        }
    }
    all.sort_by_key(|c| c.no);
    Ok(all)
}

/// The applets named in `args` by number, slug or crate name. All of them when none is named.
pub fn chosen(root: &Path, args: &[String]) -> Result<Vec<Crate>, String> {
    let all = crates(root)?;
    let names: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    if names.is_empty() {
        return Ok(all);
    }
    names
        .into_iter()
        .map(|n| {
            all.iter()
                .find(|c| c.slug == *n || c.name == *n || n.parse() == Ok(c.no))
                .cloned()
                .ok_or_else(|| format!("there is no applet called {n}"))
        })
        .collect()
}

pub fn dist(root: &Path) -> PathBuf {
    std::env::var_os("TS_DIST").map_or_else(|| root.join("dist"), PathBuf::from)
}

pub fn build(root: &Path, args: &[String]) -> Result<(), String> {
    let play = args.iter().any(|a| a == "--play");
    let list = chosen(root, args)?;
    if list.is_empty() {
        return Err("there are no applets in applets/".into());
    }
    let profile = if play { "play" } else { "release" };
    // One call for all crates uses every processor. wasm-pack then finds the work done.
    let mut cargo = Command::new("cargo");
    cargo.current_dir(root).args(["build", "--quiet", "--lib", "--target", "wasm32-unknown-unknown", "--profile", profile]);
    for c in &list {
        cargo.args(["-p", &c.name]);
    }
    run(&mut cargo)?;

    let catalog = catalog(root)?;
    let out = dist(root);
    fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    shared(root, &out)?;
    let next = AtomicUsize::new(0);
    let errors = Mutex::new(Vec::new());
    let workers = std::thread::available_parallelism().map_or(4, usize::from).min(list.len()).min(8);
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| {
                while let Some(c) = list.get(next.fetch_add(1, Ordering::Relaxed)) {
                    match package(c, &catalog, &out, play) {
                        Ok(n) => println!("{:>3} {:<36} {:>4} KB", c.no, c.slug, n / 1024),
                        Err(e) => errors.lock().unwrap_or_else(|e| e.into_inner()).push(format!("{}: {e}", c.name)),
                    }
                }
            });
        }
    });
    let errors = errors.into_inner().unwrap_or_else(|e| e.into_inner());
    if errors.is_empty() { Ok(()) } else { Err(errors.join("\n")) }
}

/// Runs a program and gives back what it printed when it fails.
pub fn run(c: &mut Command) -> Result<String, String> {
    let name = c.get_program().to_string_lossy().into_owned();
    let o = c.output().map_err(|e| format!("{name} could not be started: {e}"))?;
    let text = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    if o.status.success() { Ok(text) } else { Err(format!("{name} failed\n{text}")) }
}

/// Packs and fonts that all applets share.
fn shared(root: &Path, out: &Path) -> Result<(), String> {
    for dir in ["packs", "fonts", "licenses"] {
        copy(&root.join(dir), &out.join(dir), &|p| {
            // The parts are inputs of the packs, and the font list is inside the applets.
            let n = p.file_name().and_then(|n| n.to_str()).unwrap_or_default();
            !matches!(n, "lexicon" | "parts" | "fonts.json")
        })?;
    }
    Ok(())
}

pub fn copy(from: &Path, to: &Path, keep: &dyn Fn(&Path) -> bool) -> Result<(), String> {
    let fail = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    if from.is_dir() {
        fs::create_dir_all(to).map_err(|e| fail(to, e))?;
        for e in fs::read_dir(from).map_err(|e| fail(from, e))?.flatten().filter(|e| keep(&e.path())) {
            copy(&e.path(), &to.join(e.file_name()), keep)?;
        }
        return Ok(());
    }
    let new = fs::read(from).map_err(|e| fail(from, e))?;
    if fs::read(to).is_ok_and(|old| old == new) {
        return Ok(());
    }
    fs::write(to, new).map_err(|e| fail(to, e))
}

/// Packages one applet. Returns the size of its two files after gzip.
fn package(c: &Crate, catalog: &[Entry], out: &Path, play: bool) -> Result<usize, String> {
    let dir = out.join(&c.slug);
    let tmp = out.join(".tmp").join(&c.slug);
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let mut pack = Command::new("wasm-pack");
    pack.arg("--log-level").arg("warn").arg("build").arg(&c.dir);
    pack.args(["--target", "web", "--no-typescript", "--no-pack", "--no-opt", "--mode", "no-install", "--out-name", &c.slug]);
    pack.arg("--out-dir").arg(&tmp);
    if play {
        pack.args(["--profile", "play"]);
    } else {
        pack.arg("--release");
    }
    run(&mut pack)?;
    if tmp.join("snippets").exists() {
        return Err("a dependency brings its own JavaScript, which is not allowed".into());
    }
    let wasm = tmp.join(format!("{}_bg.wasm", c.slug));
    if !play {
        let small = tmp.join("small.wasm");
        run(Command::new("wasm-opt")
            .args([
                "-O3",
                "--enable-bulk-memory",
                "--enable-simd",
                "--enable-sign-ext",
                "--enable-mutable-globals",
                "--enable-nontrapping-float-to-int",
                "--enable-reference-types",
                "--enable-multivalue",
            ])
            .arg(&wasm)
            .arg("-o")
            .arg(&small))?;
        fs::rename(&small, &wasm).map_err(|e| e.to_string())?;
    }
    let bytes = fs::read(&wasm).map_err(|e| e.to_string())?;
    let v = format!("{:08x}", hash(&bytes) as u32);
    let file = format!("{}_bg.wasm", c.slug);
    let js = fs::read_to_string(tmp.join(format!("{}.js", c.slug))).map_err(|e| e.to_string())?;
    if !js.contains(&file) {
        return Err("the loader does not name the .wasm file".into());
    }
    // The address changes with the program, so that a browser never mixes two versions.
    // The last line starts the applet: the generated loader only offers a function for it.
    let js = format!("{}\n__wbg_init();\n", js.replace(&file, &format!("{file}?v={v}")).trim_end());
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    fs::write(dir.join(&file), &bytes).map_err(|e| e.to_string())?;
    fs::write(dir.join(format!("{}.js", c.slug)), &js).map_err(|e| e.to_string())?;
    let v = format!("{:08x}", hash(js.as_bytes()) as u32);
    fs::write(dir.join("index.html"), page(c, catalog, &v)?).map_err(|e| e.to_string())?;
    let _ = fs::remove_dir_all(&tmp);
    Ok(gzip(&bytes)? + gzip(js.as_bytes())?)
}

pub fn hash(b: &[u8]) -> u64 {
    b.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3))
}

/// Size after `gzip -9`.
pub fn gzip(b: &[u8]) -> Result<usize, String> {
    use flate2::{Compression, write::GzEncoder};
    use std::io::Write;
    let mut z = GzEncoder::new(Vec::new(), Compression::best());
    z.write_all(b).and_then(|()| z.finish()).map(|v| v.len()).map_err(|e| e.to_string())
}

/// The applet's own page, which also serves inside a frame.
fn page(c: &Crate, catalog: &[Entry], v: &str) -> Result<String, String> {
    let e = catalog.iter().find(|e| e.slug == c.slug).ok_or("the applet is not in catalog/applets.json")?;
    let (title, about, slug) = (&e.title, &e.about, &e.slug);
    Ok(format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<meta name="description" content="{about}">
<meta name="color-scheme" content="light dark">
<link rel="icon" href="data:,">
<link rel="modulepreload" href="./{slug}.js?v={v}">
<style>html, body {{ margin: 0; }}</style>
</head>
<body>
<tsumugu-applet-{slug} standalone></tsumugu-applet-{slug}>
<noscript>This applet needs JavaScript to load its WebAssembly program.</noscript>
<script type="module" src="./{slug}.js?v={v}"></script>
</body>
</html>
"#
    ))
}

/// Sizes of all built applets, by slug.
pub fn sizes(out: &Path, list: &[Crate]) -> Result<BTreeMap<String, (usize, usize)>, String> {
    let mut all = BTreeMap::new();
    for c in list {
        let read = |f: String| fs::read(out.join(&c.slug).join(&f)).map_err(|e| format!("{f}: {e}. Build the applet first."));
        all.insert(c.slug.clone(), (gzip(&read(format!("{}_bg.wasm", c.slug))?)?, gzip(&read(format!("{}.js", c.slug))?)?));
    }
    Ok(all)
}
