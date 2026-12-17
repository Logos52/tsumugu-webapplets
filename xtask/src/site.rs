//! `cargo xtask site`: the pages around the applets. It writes the gallery and the page with the
//! reasons and sources into `dist/`, and the table of applets into `README.md`. Everything comes
//! from `catalog/`. The pages hold no scripts. With `--complete` a missing applet is an error.

use crate::build;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs;
use std::path::Path;

pub const HOME: &str = "https://logos52.github.io/tsumugu-webapplets/";
const REPO: &str = "https://github.com/Logos52/tsumugu-webapplets";

#[derive(Clone, Debug, Deserialize)]
pub struct Entry {
    pub no: u32,
    pub slug: String,
    pub title: String,
    pub section: String,
    pub group: String,
    /// What the learner does, in one or two sentences.
    pub about: String,
    /// The character on the start screen and its reading.
    pub mark: String,
    pub mark_zy: String,
    /// "study" or "practice".
    pub evidence: String,
    pub why: String,
    pub sources: Vec<String>,
    /// A short remark for the gallery, such as "Needs a microphone".
    #[serde(default)]
    pub label: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Source {
    pub id: String,
    pub cite: String,
    pub title: String,
    #[serde(rename = "in")]
    pub place: String,
    pub url: String,
}

pub fn catalog(root: &Path) -> Result<Vec<Entry>, String> {
    #[derive(Deserialize)]
    struct File {
        applets: Vec<Entry>,
    }
    Ok(read::<File>(&root.join("catalog/applets.json"))?.applets)
}

fn sources(root: &Path) -> Result<Vec<Source>, String> {
    #[derive(Deserialize)]
    struct File {
        sources: Vec<Source>,
    }
    Ok(read::<File>(&root.join("catalog/sources.json"))?.sources)
}

fn read<T: serde::de::DeserializeOwned>(p: &Path) -> Result<T, String> {
    let text = fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", p.display()))
}

pub fn site(root: &Path, args: &[String]) -> Result<(), String> {
    let all = catalog(root)?;
    let refs = sources(root)?;
    let out = build::dist(root);
    let missing: Vec<&str> = all.iter().filter(|e| !out.join(&e.slug).join("index.html").exists()).map(|e| e.slug.as_str()).collect();
    fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    build::copy(&root.join("catalog"), &out.join("catalog"), &|_| true)?;
    let put = |name: &str, text: String| fs::write(out.join(name), text).map_err(|e| format!("{name}: {e}"));
    put("index.html", gallery(&all, &missing))?;
    put("why.html", why(&all, &refs))?;
    put("404.html", lost())?;
    // GitHub Pages must not treat the files as a Jekyll site.
    put(".nojekyll", String::new())?;
    readme(root, &all)?;
    println!("{} applets in {}", all.len() - missing.len(), out.join("index.html").display());
    if missing.is_empty() {
        return Ok(());
    }
    let note = format!("not built: {}", missing.join(", "));
    if args.iter().any(|a| a == "--complete") {
        return Err(note);
    }
    println!("{note}");
    Ok(())
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Entries in runs that share a key, in the order of the catalogue.
fn runs<'a>(all: &[&'a Entry], key: fn(&'a Entry) -> &'a str) -> Vec<(&'a str, Vec<&'a Entry>)> {
    let mut out: Vec<(&str, Vec<&Entry>)> = Vec::new();
    for &e in all {
        match out.iter_mut().find(|(k, _)| *k == key(e)) {
            Some((_, v)) => v.push(e),
            None => out.push((key(e), vec![e])),
        }
    }
    out
}

/// A character in a practice cell with its zhuyin, as in a Taiwanese exercise book.
fn cell(mark: &str, zy: &str) -> String {
    // The neutral-tone dot stands above the letters, the other marks beside the last one.
    let (dot, body) = zy.strip_prefix('˙').map_or(("", zy), |r| ("˙", r));
    let tone = body.chars().last().filter(|c| "ˊˇˋ".contains(*c));
    let letters = body.trim_end_matches(['ˊ', 'ˇ', 'ˋ']);
    let mut column: String = dot.chars().chain(letters.chars()).map(|c| format!("<i>{c}</i>")).collect();
    if let Some(t) = tone {
        let _ = write!(column, "<b>{t}</b>");
    }
    format!(r#"<span class="cell" aria-hidden="true"><span class="zi">{mark}</span><span class="zy"><span>{column}</span></span></span>"#)
}

fn gallery(all: &[Entry], missing: &[&str]) -> String {
    let list: Vec<&Entry> = all.iter().collect();
    let sections = runs(&list, |e| &e.section);
    let mut pick = format!(r#"<label><input type="radio" name="part" value="all" checked><span>All {}</span></label>"#, all.len());
    let mut show = String::new();
    let mut body = String::new();
    for (name, entries) in &sections {
        let id = name.to_lowercase();
        let _ = write!(pick, r#"<label><input type="radio" name="part" value="{id}"><span>{name} {}</span></label>"#, entries.len());
        let _ = writeln!(show, r#"body:has([value="{id}"]:checked) section:not(#{id}) {{ display: none; }}"#);
        let _ = write!(body, r#"<section id="{id}" aria-labelledby="h-{id}"><h2 id="h-{id}">{name}</h2><div class="groups">"#);
        for (group, entries) in runs(entries, |e| &e.group) {
            let _ = write!(body, r#"<div class="group"><h3>{}</h3><ul>"#, esc(group));
            for e in entries {
                let built = !missing.contains(&e.slug.as_str());
                let label = if built { e.label.as_deref() } else { Some("Not ready yet") };
                let label = label.map_or(String::new(), |l| format!(r#" <em>{}</em>"#, esc(l)));
                let text = format!(
                    r#"{}<span class="text"><strong>{}</strong><span>{}{label}</span></span>"#,
                    cell(&e.mark, &e.mark_zy),
                    esc(&e.title),
                    esc(&e.about)
                );
                if built {
                    let _ = write!(body, r#"<li><a class="item" href="./{}/">{text}</a></li>"#, e.slug);
                } else {
                    let _ = write!(body, r#"<li><span class="item">{text}</span></li>"#);
                }
            }
            body.push_str("</ul></div>");
        }
        body.push_str("</div></section>\n");
    }
    // Only applets that can be used at once.
    let first: Vec<String> = ["guided-tracing", "sentence-unjumble", "four-way-match-board", "write-from-memory"]
        .iter()
        .filter_map(|slug| all.iter().find(|e| e.slug == *slug && e.label.is_none() && !missing.contains(slug)))
        .take(3)
        .map(|e| format!(r#"<a href="./{}/">{}</a>"#, e.slug, esc(&e.title)))
        .collect();
    let first = match first.split_last() {
        Some((last, [])) => format!("<p>New here? Try {last}.</p>"),
        Some((last, rest)) => format!("<p>New here? Try {} or {last}.</p>", rest.join(", ")),
        None => String::new(),
    };
    let head = format!(
        r#"<header class="top">{}<div><h1>Tsumugu web applets</h1>
<p>{} short exercises for learning Chinese as it is used in Taiwan. They run in your browser, they are free, and they need no account.</p>
{first}</div></header>
<fieldset class="pick"><legend>Show</legend>{pick}</fieldset>"#,
        cell("練", "ㄌㄧㄢˋ"),
        all.len()
    );
    let foot = format!(
        r#"<footer><p>Every applet is a small program written in Rust. It keeps your progress in this browser and sends it nowhere.</p>
<p><a href="./why.html">Why these exercises, with sources</a></p>
<p><a href="{REPO}">Source code and how to put an applet on your own page</a></p>
<p><a href="{REPO}/tree/main/licenses">Licences of the fonts and the stroke data</a></p></footer>"#
    );
    page(
        "Tsumugu web applets",
        &format!("{} short exercises for learning Chinese as it is used in Taiwan, written in Rust.", all.len()),
        &show,
        &format!("{head}\n<main>\n{body}</main>\n{foot}"),
    )
}

fn why(all: &[Entry], refs: &[Source]) -> String {
    let list: Vec<&Entry> = all.iter().collect();
    let by: BTreeMap<&str, &Source> = refs.iter().map(|s| (s.id.as_str(), s)).collect();
    let mut body = String::from(
        r#"<header class="plain"><p><a href="./">All applets</a></p><h1>Why these exercises</h1>
<p>This page gives the reason for each exercise and where the reason comes from. “Studies” means that studies support exercises of this kind. “Practice” means that teachers use them and that studies say little about them. The studies did not test these programs.</p></header>
<main class="plain">"#,
    );
    for (name, entries) in runs(&list, |e| &e.section) {
        let _ = write!(body, "<h2>{name}</h2><dl>");
        for e in entries {
            let from = if e.evidence == "study" { "Studies" } else { "Practice" };
            let cites: Vec<String> = e
                .sources
                .iter()
                .filter_map(|s| by.get(s.as_str()))
                .map(|s| format!(r##"<a href="#{}">{}</a>"##, s.id, esc(if s.cite == "Wikipedia" { &s.title } else { &s.cite })))
                .collect();
            let cites = if cites.is_empty() { String::new() } else { format!(" {}.", cites.join("; ")) };
            let _ = write!(
                body,
                r#"<dt><a href="./{}/">{}</a></dt><dd>{} <small><b>{from}.</b>{cites}</small></dd>"#,
                e.slug,
                esc(&e.title),
                esc(&e.why)
            );
        }
        body.push_str("</dl>");
    }
    body.push_str(r#"<h2>Sources</h2><ul class="refs">"#);
    for s in refs {
        let _ = write!(
            body,
            r#"<li id="{}">{}. <a href="{}">{}</a>. {}.</li>"#,
            s.id,
            esc(&s.cite),
            esc(&s.url),
            esc(s.title.trim_end_matches('?')),
            esc(&s.place)
        );
    }
    body.push_str("</ul></main>");
    page("Why these exercises", "The reason for each exercise, and the studies behind it.", "", &body)
}

fn lost() -> String {
    format!(
        r#"<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Page not found</title><style>body{{font:18px/1.5 system-ui,sans-serif;margin:15vh auto;max-width:34rem;padding:0 20px}}</style><h1>Page not found</h1><p>There is no page at this address. <a href="{HOME}">See all applets</a>.</p></html>
"#
    )
}

fn page(title: &str, about: &str, style: &str, body: &str) -> String {
    format!(
        r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<meta name="description" content="{about}">
<meta name="color-scheme" content="light dark">
<link rel="icon" href="data:,">
<style>
{CSS}{style}</style>
</head>
<body>
{body}
</body>
</html>
"##
    )
}

const CSS: &str = include_str!("site.css");

/// Writes the table of applets between the two marks in `README.md`.
fn readme(root: &Path, all: &[Entry]) -> Result<(), String> {
    const OPEN: &str = "<!-- applets: written by cargo xtask site -->\n";
    const CLOSE: &str = "<!-- /applets -->";
    let path = root.join("README.md");
    let old = fs::read_to_string(&path).map_err(|e| format!("README.md: {e}"))?;
    let (Some(a), Some(z)) = (old.find(OPEN), old.find(CLOSE)) else { return Err("README.md has no place for the table".into()) };
    let mut t = String::new();
    let list: Vec<&Entry> = all.iter().collect();
    for (name, entries) in runs(&list, |e| &e.section) {
        let _ = write!(t, "\n### {name}\n\n| | Applet | What you do |\n|---|---|---|\n");
        for e in entries {
            let label = e.label.as_ref().map_or(String::new(), |l| format!(" {l}."));
            let _ = writeln!(t, "| {} | [{}]({HOME}{}/) | {}{label} |", e.no, e.title, e.slug, e.about);
        }
    }
    let new = format!("{}{OPEN}{t}\n{}", &old[..a], &old[z..]);
    if new == old { Ok(()) } else { fs::write(&path, new).map_err(|e| e.to_string()) }
}
