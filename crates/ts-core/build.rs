use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

fn main() -> io::Result<()> {
    let packs = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap_or_default()).join("../../packs");
    println!("cargo::rerun-if-changed={}", packs.display());
    let mut table = String::from("const PACKS: &[(&str, &str)] = &[\n");
    for path in sorted(&packs)? {
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let files = if path.is_dir() { sorted(&path)? } else { vec![path.clone()] };
        let files: Vec<PathBuf> = files.into_iter().filter(|f| f.extension().is_some_and(|e| e == "json")).collect();
        if !files.is_empty() {
            let end = if path.is_dir() { "/" } else { "" };
            let _ = writeln!(table, "    (\"{name}{end}\", \"{:08x}\"),", hash(&files)? >> 32);
        }
    }
    table.push_str("];\n");
    fs::write(Path::new(&env::var("OUT_DIR").unwrap_or_default()).join("packs.rs"), table)
}

fn sorted(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut all = fs::read_dir(dir)?.map(|e| e.map(|e| e.path())).collect::<io::Result<Vec<_>>>()?;
    all.sort();
    Ok(all)
}

fn hash(files: &[PathBuf]) -> io::Result<u64> {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for f in files {
        let name = f.file_name().unwrap_or_default().as_encoded_bytes();
        for b in name.iter().chain(&fs::read(f)?) {
            h = (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    Ok(h)
}
