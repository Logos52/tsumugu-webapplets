//! Cuts the two fonts of the applets down to the characters that the packs and the
//! programs use: `cargo xtask fonts <folder>`.
//!
//! The folder holds the original files, which are not in this repository:
//!
//! - `TW-Kai.ttf` from <https://data.cns11643.gov.tw/opendata/Fonts_Kai.zip>
//! - `Andika-Regular.ttf` and `Andika-Bold.ttf` from <https://software.sil.org/andika/>
//!
//! The Kai font is written as several files. A browser loads only the files whose
//! characters are on the page.

use fontcull_klippa::{Plan, SubsetFlags, subset_font};
use fontcull_read_fonts::collections::IntSet;
use fontcull_skrifa::{FontRef, Tag};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use ts_lang::script::is_han;

const KAI: &str = "Characters selected from TW-Kai. Copyright Ministry of Digital Affairs, Taiwan; SIL Open Font License 1.1 chosen.";

/// Han characters per file.
const PER_FILE: usize = 110;

pub fn fonts(root: &Path, args: &[String]) -> Result<(), String> {
    let from = args
        .first()
        .map(PathBuf::from)
        .ok_or("usage: cargo xtask fonts <folder with TW-Kai.ttf, Andika-Regular.ttf and Andika-Bold.ttf>")?;
    let used = used(root)?;
    let out = root.join("fonts");
    fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    for old in fs::read_dir(&out).map_err(|e| e.to_string())?.flatten() {
        if old.path().extension().is_some_and(|e| e == "woff2") {
            fs::remove_file(old.path()).map_err(|e| e.to_string())?;
        }
    }
    let mut list: Vec<serde_json::Value> = Vec::new();

    let kai = read(&from.join("TW-Kai.ttf"))?;
    let has = coverage(&kai)?;
    let (mut han, mut rest): (Vec<(char, u32)>, BTreeSet<char>) = (vec![], BTreeSet::new());
    for (&c, &n) in &used {
        if is_han(c) {
            han.push((c, n));
        } else if is_cjk(c) {
            rest.insert(c);
        }
    }
    // All of zhuyin, its tone marks and the common marks, whether or not a pack uses them yet.
    rest.extend(('\u{3105}'..='\u{3129}').chain("ˊˇˋ˙，。、；：？！「」『』（）…—～《》〈〉　".chars()));
    let missing: String = han.iter().map(|h| h.0).chain(rest.iter().copied()).filter(|c| !has.contains(*c as u32)).collect();
    if !missing.is_empty() {
        println!("not in TW-Kai, so the browser's own font shows them: {missing}");
    }
    // The most used characters first, so that a page needs few files.
    han.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut groups: Vec<BTreeSet<char>> = vec![rest];
    for g in han.chunks(PER_FILE) {
        groups.push(g.iter().map(|h| h.0).collect());
    }
    for (i, g) in groups.iter().enumerate() {
        let g: BTreeSet<char> = g.iter().copied().filter(|c| has.contains(*c as u32)).collect();
        list.push(write(&out, &format!("kai-{i:02}.woff2"), "TS Kai", "400", &kai, &g, KAI)?);
    }

    // The gallery shows one character of every applet. One small file holds them all.
    let marks: BTreeSet<char> =
        crate::site::catalog(root)?.iter().flat_map(|e| e.mark.chars()).chain(['練']).chain(groups[0].iter().copied()).collect();
    write(&out, "marks.woff2", "TS Marks", "400", &kai, &marks.into_iter().filter(|c| has.contains(*c as u32)).collect(), KAI)?;

    let latin: BTreeSet<char> = (' '..='~')
        .chain("āáǎàēéěèīíǐìōóǒòūúǔùǖǘǚǜüêĀÁǍÀĒÉĚÈŌÓǑÒ’‘“”–—…×÷·•°✓←→↑↓½¼\u{a0}".chars())
        .chain(used.keys().copied().filter(|c| !c.is_ascii() && !is_han(*c) && !is_cjk(*c)))
        .collect();
    for (file, weight, name) in [("Andika-Regular.ttf", "400", "text-400.woff2"), ("Andika-Bold.ttf", "700", "text-700.woff2")] {
        let font = read(&from.join(file))?;
        let has = coverage(&font)?;
        let missing: String = latin.iter().filter(|c| !has.contains(**c as u32)).collect();
        if !missing.is_empty() {
            println!("not in {file}: {missing}");
        }
        let g = latin.iter().copied().filter(|c| has.contains(*c as u32)).collect();
        let note = "Characters selected from a font by SIL Global; SIL Open Font License 1.1. Renamed because the licence reserves the original name.";
        list.push(write(&out, name, "TS Text", weight, &font, &g, note)?);
    }
    let json = format!("[\n{}\n]\n", list.iter().map(|v| format!("  {v}")).collect::<Vec<_>>().join(",\n"));
    fs::write(out.join("fonts.json"), json).map_err(|e| e.to_string())?;
    println!("{} Han characters in {} files", han.len(), groups.len() - 1);
    Ok(())
}

/// Zhuyin, tone marks and CJK punctuation. The Kai font draws them, so that they match.
fn is_cjk(c: char) -> bool {
    matches!(c, '\u{3000}'..='\u{303f}' | '\u{3100}'..='\u{312f}' | '\u{31a0}'..='\u{31e3}' | '\u{ff00}'..='\u{ffef}' | 'ˊ' | 'ˇ' | 'ˋ' | '˙' | '…' | '—')
}

fn read(p: &Path) -> Result<Vec<u8>, String> {
    fs::read(p).map_err(|e| format!("{}: {e}", p.display()))
}

/// Every character in the packs and programs, with how often it occurs.
fn used(root: &Path) -> Result<BTreeMap<char, u32>, String> {
    let mut all = BTreeMap::new();
    let mut todo: Vec<PathBuf> =
        ["packs", "catalog", "applets", "crates/ts-core/src", "crates/ts-kit/src"].iter().map(|d| root.join(d)).collect();
    while let Some(p) = todo.pop() {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string();
        if p.is_dir() {
            // Stroke data is drawn from its own outlines, not from the font.
            if !matches!(name.as_str(), "strokes" | "target" | "tests") {
                todo.extend(fs::read_dir(&p).map_err(|e| e.to_string())?.flatten().map(|e| e.path()));
            }
        } else if (name.ends_with(".json") && name != "strokes.json") || name.ends_with(".rs") {
            let text = fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            for c in text.chars().filter(|c| !c.is_ascii() && !c.is_control() && *c != '\u{feff}') {
                *all.entry(c).or_insert(0) += 1;
            }
        }
    }
    Ok(all)
}

fn coverage(font: &[u8]) -> Result<IntSet<u32>, String> {
    use fontcull_skrifa::MetadataProvider;
    let f = FontRef::new(font).map_err(|e| format!("not a font: {e}"))?;
    let mut s = IntSet::empty();
    for (c, _) in f.charmap().mappings() {
        s.insert(c);
    }
    Ok(s)
}

fn write(
    out: &Path,
    file: &str,
    family: &str,
    weight: &str,
    font: &[u8],
    chars: &BTreeSet<char>,
    note: &str,
) -> Result<serde_json::Value, String> {
    let f = FontRef::new(font).map_err(|e| format!("{file}: {e}"))?;
    let mut codes: IntSet<u32> = IntSet::empty();
    codes.extend(chars.iter().map(|c| *c as u32));
    let mut drop: IntSet<Tag> = IntSet::empty();
    for t in [b"FFTM", b"GDEF", b"GPOS", b"GSUB", b"Silt", b"vhea", b"vmtx", b"DSIG", b"cvt ", b"fpgm", b"prep"] {
        drop.insert(Tag::new(t));
    }
    let none = IntSet::empty();
    let plan = Plan::new(
        &IntSet::empty(),
        &codes,
        &f,
        SubsetFlags::SUBSET_FLAGS_NO_HINTING,
        &drop,
        &IntSet::empty(),
        &IntSet::empty(),
        &IntSet::empty(),
        &none,
    );
    let small = subset_font(&f, &plan).map_err(|e| format!("{file}: {e:?}"))?;
    let named = rename(&small, family, weight, note)?;
    let woff = fontcull::compress_to_woff2(&named).map_err(|e| format!("{file}: {e}"))?;
    fs::write(out.join(file), &woff).map_err(|e| format!("{file}: {e}"))?;
    // FNV-1a, so that a changed file gets a new address.
    let hash = woff.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3));
    println!("{file}: {} characters, {} bytes", chars.len(), woff.len());
    Ok(serde_json::json!({ "family": family, "file": format!("{file}?{:08x}", hash as u32), "weight": weight, "range": ranges(chars) }))
}

fn ranges(chars: &BTreeSet<char>) -> String {
    let mut out: Vec<(u32, u32)> = Vec::new();
    for c in chars.iter().map(|c| *c as u32) {
        match out.last_mut() {
            Some(r) if r.1 + 1 == c => r.1 = c,
            _ => out.push((c, c)),
        }
    }
    out.iter().map(|(a, b)| if a == b { format!("U+{a:X}") } else { format!("U+{a:X}-{b:X}") }).collect::<Vec<_>>().join(",")
}

/// Replaces the name table. The original copyright and licence lines stay.
fn rename(font: &[u8], family: &str, weight: &str, note: &str) -> Result<Vec<u8>, String> {
    let u16_at = |b: &[u8], o: usize| -> usize { b.get(o..o + 2).map_or(0, |x| usize::from(u16::from_be_bytes([x[0], x[1]]))) };
    let u32_at = |b: &[u8], o: usize| -> usize { (u16_at(b, o) << 16) | u16_at(b, o + 2) };
    let n = u16_at(font, 4);
    let mut tables: Vec<([u8; 4], Vec<u8>)> = (0..n)
        .map(|i| {
            let r = 12 + 16 * i;
            let (o, l) = (u32_at(font, r + 8), u32_at(font, r + 12));
            ([font[r], font[r + 1], font[r + 2], font[r + 3]], font[o..o + l].to_vec())
        })
        .collect();
    let old = tables.iter().find(|t| &t.0 == b"name").map(|t| t.1.clone()).unwrap_or_default();
    let text = |id: usize| -> Option<String> {
        let (count, store) = (u16_at(&old, 2), u16_at(&old, 4));
        (0..count).map(|i| 6 + 12 * i).find(|r| u16_at(&old, *r) == 3 && u16_at(&old, r + 4) == 0x409 && u16_at(&old, r + 6) == id).map(
            |r| {
                let (l, o) = (u16_at(&old, r + 8), store + u16_at(&old, r + 10));
                let units: Vec<u16> = old[o..o + l].as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes(*c)).collect();
                String::from_utf16_lossy(&units)
            },
        )
    };
    let style = if weight == "700" { "Bold" } else { "Regular" };
    let post = format!("{}-{style}", family.replace(' ', ""));
    let licence = text(13).unwrap_or_else(|| "This Font Software is licensed under the SIL Open Font License, Version 1.1.".into());
    let names: Vec<(u16, String)> = vec![
        (0, text(0).unwrap_or_default()),
        (1, family.into()),
        (2, style.into()),
        (3, post.clone()),
        (4, format!("{family} {style}")),
        (5, text(5).unwrap_or_else(|| "Version 1.0".into())),
        (6, post),
        (10, note.into()),
        (13, licence),
        (14, "https://openfontlicense.org".into()),
    ];
    let mut records = Vec::new();
    let mut store: Vec<u8> = Vec::new();
    for (id, s) in &names {
        let bytes: Vec<u8> = s.encode_utf16().flat_map(u16::to_be_bytes).collect();
        for v in [3, 1, 0x409, *id, bytes.len() as u16, store.len() as u16] {
            records.extend(v.to_be_bytes());
        }
        store.extend(bytes);
    }
    let mut table: Vec<u8> = [0u16, names.len() as u16, 6 + 12 * names.len() as u16].iter().flat_map(|v| v.to_be_bytes()).collect();
    table.extend(records);
    table.extend(store);
    tables.retain(|t| &t.0 != b"name");
    tables.push((*b"name", table));
    tables.sort_by_key(|t| t.0);

    let sum = |b: &[u8]| {
        b.chunks(4).fold(0u32, |s, c| {
            s.wrapping_add(u32::from_be_bytes([c[0], *c.get(1).unwrap_or(&0), *c.get(2).unwrap_or(&0), *c.get(3).unwrap_or(&0)]))
        })
    };
    let count = tables.len() as u16;
    let log = 15 - count.leading_zeros() as u16;
    let range = 16 << log;
    let mut head: Vec<u8> = font[0..4].to_vec();
    for v in [count, range, log, count * 16 - range] {
        head.extend(v.to_be_bytes());
    }
    let mut at = 12 + 16 * tables.len();
    let mut body: Vec<u8> = Vec::new();
    let mut adjust = None;
    for (tag, data) in &mut tables {
        if tag == b"head" {
            data[8..12].fill(0);
            adjust = Some(at + 8);
        }
        head.extend(*tag);
        for v in [sum(data), at as u32, data.len() as u32] {
            head.extend(v.to_be_bytes());
        }
        body.extend(data.iter());
        body.resize(body.len().div_ceil(4) * 4, 0);
        at = 12 + 16 * usize::from(count) + body.len();
    }
    head.extend(body);
    let adjust = adjust.ok_or("the font has no head table")?;
    let whole = 0xB1B0_AFBAu32.wrapping_sub(sum(&head));
    head[adjust..adjust + 4].copy_from_slice(&whole.to_be_bytes());
    Ok(head)
}
