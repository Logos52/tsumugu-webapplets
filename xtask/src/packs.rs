use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;
use std::path::Path;
use ts_lang::lexicon::{Lexicon, parse_reading};
use ts_lang::sandhi;
use ts_lang::script::{is_han, simplified_only};
use ts_lang::syllable::Syl;
use ts_packs::*;

#[derive(Deserialize)]
struct VocabPack {
    items: Vec<VocabItem>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
struct VocabItem {
    id: String,
    hanzi: String,
    zhuyin: String,
    pinyin: String,
    gloss: String,
    #[serde(default)]
    pos: Option<String>,
    #[serde(default)]
    measure_words: Vec<String>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    lesson: Option<Value>,
    #[serde(default)]
    audio: Vec<AudioRef>,
}

#[derive(Deserialize)]
struct StrokeFile {
    c: String,
    #[serde(flatten)]
    data: StrokeData,
}

#[derive(Default)]
struct Packs {
    lexicon: Option<Vec<LexEntry>>,
    vocab: Option<VocabPack>,
    sentences: Option<SentencePack>,
    stories: Option<StoryPack>,
    patterns: Option<PatternPack>,
    grammar: Option<GrammarPack>,
    drills: Option<DrillPack>,
    classifiers: Option<ClassifierPack>,
    collocations: Option<CollocationPack>,
    scenes: Option<ScenePack>,
    sounds: Option<SoundPack>,
    components: Option<ComponentPack>,
    strokes: Option<StrokePack>,
    writing: Option<WritingPack>,
    radicals: Option<RadicalPack>,
    pictures: Option<PicturePack>,
    checker: Option<CheckerPack>,
    objects: Option<ObjectPack>,
    lessons: Option<LessonPack>,
    book1: Option<BookPack>,

    stroke_files: StrokePack,

    stroke_index: Option<String>,
    stroke_parts: Option<String>,
    painted: Option<BTreeSet<String>>,
}

struct Problem {
    file: String,
    id: String,
    text: String,
}

#[derive(Default)]
struct Report {
    errors: Vec<Problem>,
    warnings: Vec<Problem>,
}

impl Report {
    fn error(&mut self, file: &str, id: &str, text: impl Into<String>) {
        self.errors.push(Problem { file: file.into(), id: id.into(), text: text.into() });
    }
    fn warn(&mut self, file: &str, id: &str, text: impl Into<String>) {
        self.warnings.push(Problem { file: file.into(), id: id.into(), text: text.into() });
    }
}

pub fn packs(root: &Path, args: &[String]) -> Result<(), String> {
    if let Some(other) = args.iter().find(|a| *a != "--stats") {
        return Err(format!("unknown option {other}\nusage: cargo xtask packs [--stats]"));
    }
    let folder = root.join("packs");
    let mut report = Report::default();

    let parts = read_folder(&folder.join("lexicon"))?;
    let mut files = read_folder(&folder)?;
    if parts.is_empty() {
        report.warn("lexicon", "", "packs/lexicon/ has no files, so lexicon.json was not rebuilt");
    } else {
        let merged = merge(&parts, &mut report);
        let text = write_lexicon(&merged)?;
        if report.errors.is_empty() {
            if files.get("lexicon") != Some(&text) {
                let path = folder.join("lexicon.json");
                std::fs::write(&path, &text).map_err(|e| format!("{}: {e}", path.display()))?;
            }
        } else {
            report.warn("lexicon.json", "", "not written, because the lexicon files have errors");
        }
        files.insert("lexicon".into(), text);
    }

    let mut packs = load(&files, &mut report);
    let strokes = read_folder(&folder.join("strokes"))?;
    packs.stroke_files = stroke_files(&strokes, &mut report);
    packs.stroke_index = strokes.get("index").cloned();
    packs.stroke_parts = strokes.get("parts").cloned();
    packs.painted = Some(read_folder(&folder.join("painted"))?.into_keys().collect());
    check(&packs, &mut report);
    recordings(&folder, &files, &mut report);

    if args.iter().any(|a| a == "--stats") {
        for (name, count) in stats(&packs) {
            println!("{name:<14}{count}");
        }
    }
    let line = |kind: &str, p: &Problem| {
        let id = if p.id.is_empty() { String::new() } else { format!(" [{}]", p.id) };
        println!("{kind}: {}{id}: {}", p.file, p.text);
    };
    report.errors.iter().for_each(|p| line("error", p));
    report.warnings.iter().for_each(|p| line("warning", p));
    let (errors, warnings) = (report.errors.len(), report.warnings.len());
    println!("packs: {errors} errors, {warnings} warnings");
    if errors == 0 { Ok(()) } else { Err(format!("the packs have {errors} errors")) }
}

fn read_folder(folder: &Path) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    if !folder.is_dir() {
        return Ok(out);
    }
    let fail = |e: std::io::Error| format!("{}: {e}", folder.display());
    for entry in std::fs::read_dir(folder).map_err(fail)? {
        let path = entry.map_err(fail)?.path();
        if path.extension().is_some_and(|e| e == "json")
            && let Some(name) = path.file_stem().and_then(|s| s.to_str())
        {
            let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            out.insert(name.to_string(), text);
        }
    }
    Ok(out)
}

fn merge(parts: &BTreeMap<String, String>, report: &mut Report) -> Vec<LexEntry> {
    let mut words: BTreeMap<String, (LexEntry, String)> = BTreeMap::new();
    for (name, text) in parts {
        let file = format!("lexicon/{name}.json");
        let entries: Vec<LexEntry> = match serde_json::from_str(text) {
            Ok(v) => v,
            Err(e) => {
                report.error(&file, "", format!("cannot be read: {e}"));
                continue;
            }
        };
        for e in entries {
            let Some((first, origin)) = words.get_mut(&e.w) else {
                words.insert(e.w.clone(), (e, file.clone()));
                continue;
            };
            let clash = |field: String| format!("{origin} and {file} give this word a different {field}; use one in both");
            if first.zy != e.zy || first.py != e.py {
                let (a, b) = (&*first, &e);
                let field = format!("reading ({} {} and {} {})", a.zy, a.py, b.zy, b.py);
                report.error(&file, &e.w, clash(field));
            } else if first.en != e.en {
                let field = format!("gloss (\"{}\" and \"{}\")", first.en, e.en);
                report.error(&file, &e.w, clash(field));
            }
            match (&first.pos, &e.pos) {
                (Some(a), Some(b)) if a != b => {
                    let field = format!("part of speech ({a} and {b})");
                    report.warn(&file, &e.w, clash(field) + " (the first is used)");
                }
                (None, Some(_)) => first.pos = e.pos,
                _ => {}
            }
            if first.mw.is_empty() {
                first.mw = e.mw;
            } else if !e.mw.is_empty() && first.mw != e.mw {
                let field = format!("measure words ({} and {})", first.mw.join(" "), e.mw.join(" "));
                report.warn(&file, &e.w, clash(field) + " (the first is used)");
            }
        }
    }
    words.into_values().map(|(e, _)| e).collect()
}

fn write_lexicon(entries: &[LexEntry]) -> Result<String, String> {
    let lines: Result<Vec<String>, _> = entries.iter().map(serde_json::to_string).collect();
    let lines = lines.map_err(|e| format!("lexicon.json: {e}"))?;
    Ok(format!("[\n{}\n]\n", lines.join(",\n")))
}

fn load(files: &BTreeMap<String, String>, report: &mut Report) -> Packs {
    fn read<T: DeserializeOwned>(
        files: &BTreeMap<String, String>,
        known: &mut BTreeSet<String>,
        report: &mut Report,
        name: &str,
    ) -> Option<T> {
        known.insert(name.to_string());
        let file = format!("{name}.json");
        let Some(text) = files.get(name) else {
            report.warn(&file, "", "the file is missing, so nothing that needs it was checked");
            return None;
        };
        match serde_json::from_str(text) {
            Ok(v) => Some(v),
            Err(e) => {
                report.error(&file, "", format!("does not have the expected shape: {e}"));
                None
            }
        }
    }
    let mut known = BTreeSet::new();
    macro_rules! load_packs {
        ($($name:ident),*) => {
            Packs {
                $($name: read(files, &mut known, report, stringify!($name)),)*
                stroke_files: StrokePack::new(),
                stroke_index: None,
                stroke_parts: None,
                painted: None,
            }
        };
    }
    let packs = load_packs!(
        lexicon,
        vocab,
        sentences,
        stories,
        patterns,
        grammar,
        drills,
        classifiers,
        collocations,
        scenes,
        sounds,
        components,
        strokes,
        writing,
        radicals,
        pictures,
        checker,
        objects,
        lessons,
        book1
    );
    for (name, text) in files {
        let file = format!("{name}.json");
        if !known.contains(name) {
            report.warn(&file, "", "this file name is not a known pack, so only its text was checked");
        }

        if name != "strokes"
            && let Ok(v) = serde_json::from_str::<Value>(text)
        {
            find_simplified(&file, "", &v, report);
        }
    }
    packs
}

fn stroke_files(files: &BTreeMap<String, String>, report: &mut Report) -> StrokePack {
    let mut out = StrokePack::new();
    for (name, text) in files.iter().filter(|(name, _)| *name != "index" && *name != "parts") {
        let file = format!("strokes/{name}.json");
        match serde_json::from_str::<StrokeFile>(text) {
            Ok(s) => {
                if out.insert(s.c.clone(), s.data).is_some() {
                    report.error(&file, &s.c, "another file in strokes/ has the same character");
                }
            }
            Err(e) => report.error(&file, "", format!("does not have the expected shape: {e}")),
        }
    }
    out
}

const PART_SHAPES: &str = "尔亲从开号亏杀圣复离宁声无气网儿广厂关与业隶";
const SHAPE_PACKS: [&str; 5] = ["components.json", "radicals.json", "writing.json", "strokes.json", "strokes/"];

fn simplified_in(file: &str, text: &str) -> Vec<char> {
    let mut found = simplified_only(text);
    if SHAPE_PACKS.contains(&file) {
        found.retain(|c| !PART_SHAPES.contains(*c));
    }
    found
}

fn find_simplified(file: &str, id: &str, v: &Value, report: &mut Report) {
    let mut text = |s: &str| {
        let found = simplified_in(file, s);
        if !found.is_empty() {
            let list: String = found.iter().collect();
            report.error(file, id, format!("Simplified characters {list} in \"{s}\""));
        }
    };
    match v {
        Value::String(s) => text(s),
        Value::Array(list) => list.iter().for_each(|v| find_simplified(file, id, v, report)),
        Value::Object(map) => {
            map.keys().for_each(|k| text(k));
            let own = ["id", "w", "c", "hanzi"].iter().find_map(|k| map.get(*k)?.as_str());
            let id = own.filter(|_| id.is_empty() || map.contains_key("id")).unwrap_or(id);
            for (k, v) in map {
                let id = if id.is_empty() && v.is_object() { k } else { id };
                find_simplified(file, id, v, report);
            }
        }
        _ => {}
    }
}

fn recordings(folder: &Path, files: &BTreeMap<String, String>, report: &mut Report) {
    fn walk(v: &Value, file: &str, id: &str, folder: &Path, report: &mut Report) {
        match v {
            Value::Array(list) => list.iter().for_each(|x| walk(x, file, id, folder, report)),
            Value::Object(map) => {
                let id = ["id", "w", "hanzi"].iter().find_map(|k| map.get(*k)?.as_str()).unwrap_or(id);
                for (k, x) in map {
                    match (k.as_str(), x) {
                        ("audio", Value::Array(list)) => list.iter().for_each(|a| one(a, file, id, folder, report)),
                        ("audio", _) => report.error(file, id, "audio is not a list"),
                        _ => walk(x, file, id, folder, report),
                    }
                }
            }
            _ => {}
        }
    }
    fn one(a: &Value, file: &str, id: &str, folder: &Path, report: &mut Report) {
        let field = |k: &str| a.get(k).and_then(Value::as_str).unwrap_or_default().trim();
        if field("speaker").is_empty() {
            report.error(file, id, "a recording has no speaker");
        }
        let url = field("url");
        if url.is_empty() {
            report.error(file, id, "a recording has no url");
        } else if !url.contains(':') && (url.starts_with('/') || url.split('/').any(|p| p == "..") || !folder.join(url).is_file()) {
            report.error(file, id, format!("the recording {url} is not a file in packs/"));
        }
    }
    for (name, text) in files.iter().filter(|(name, _)| *name != "strokes") {
        if let Ok(v) = serde_json::from_str::<Value>(text) {
            walk(&v, &format!("{name}.json"), "", folder, report);
        }
    }
}

fn check(p: &Packs, report: &mut Report) {
    let mut c = Checker {
        p,
        lexicon: p.lexicon.clone().map(Lexicon::new),
        patterns: p.patterns.as_ref().map(|p| p.patterns.iter().map(|p| p.id.as_str()).collect::<BTreeSet<_>>()),
        report,
        file: "",
        id: String::new(),
        no_entry: BTreeSet::new(),
    };
    c.lexicon();
    c.vocab();
    c.book();
    c.painted();
    c.sentences();
    c.stories();
    c.pattern_pack();
    c.grammar();
    c.drills();
    c.classifiers();
    c.collocations();
    c.scenes();
    c.sounds();
    c.components();
    c.strokes();
    c.stroke_index();
    c.stroke_parts();
    c.writing();
    c.radicals();
    c.pictures();
    c.grammar_check();
    c.objects();
    c.lessons();
}

struct Checker<'a> {
    p: &'a Packs,
    lexicon: Option<Lexicon>,
    patterns: Option<BTreeSet<&'a str>>,
    report: &'a mut Report,

    file: &'static str,
    id: String,

    no_entry: BTreeSet<String>,
}

fn join(list: impl IntoIterator<Item = impl AsRef<str>>) -> String {
    list.into_iter().map(|s| s.as_ref().to_string()).collect::<Vec<_>>().join(" ")
}

impl Checker<'_> {
    fn open(&mut self, file: &'static str) {
        self.file = file;
        self.id.clear();
    }

    fn close(&mut self) {
        self.id.clear();
        let words = std::mem::take(&mut self.no_entry);
        if !words.is_empty() && self.lexicon.is_some() {
            self.warn(format!("words without a lexicon entry or reading: {}", join(words)));
        }
    }

    fn at(&mut self, id: &str) {
        self.id = id.to_string();
    }

    fn error(&mut self, text: impl Into<String>) {
        self.report.error(self.file, &self.id, text);
    }

    fn warn(&mut self, text: impl Into<String>) {
        self.report.warn(self.file, &self.id, text);
    }

    fn unique<'b>(&mut self, what: &str, ids: impl IntoIterator<Item = &'b str>) {
        let mut seen = BTreeSet::new();
        for id in ids {
            if id.trim().is_empty() {
                self.error(format!("a {what} is empty"));
            } else if !seen.insert(id) {
                self.error(format!("the {what} \"{id}\" is used more than once"));
            }
        }
    }

    fn count(&mut self, what: &str, n: usize, allowed: RangeInclusive<usize>) {
        if !allowed.contains(&n) {
            let (low, high) = allowed.into_inner();
            let want = match high {
                _ if low == high => low.to_string(),
                usize::MAX => format!("at least {low}"),
                _ => format!("{low} to {high}"),
            };
            self.error(format!("there are {n} {what}, and there must be {want}"));
        }
    }

    fn index(&mut self, what: &str, i: usize, len: usize) -> bool {
        if i >= len {
            self.error(format!("{what} is {i}, but there are only {len} (counting from 0)"));
        }
        i < len
    }

    fn marks(&mut self, what: &str, list: &[usize], t: &[Tok]) {
        if list.is_empty() {
            self.error(format!("{what} is empty"));
        }
        for (n, i) in list.iter().enumerate() {
            if self.index(what, *i, t.len()) && t[*i].is_punct() {
                self.error(format!("{what} points to the punctuation mark at {i}"));
            }
            if list[..n].contains(i) {
                self.error(format!("{what} holds {i} twice"));
            }
        }
    }

    fn options<'b>(&mut self, list: impl IntoIterator<Item = &'b str>, answer: usize) {
        let list: Vec<&str> = list.into_iter().collect();
        self.count("options", list.len(), 2..=usize::MAX);
        self.unique("option", list.iter().copied());
        self.index("answer", answer, list.len());
    }

    fn level(&mut self, level: u8) {
        if !(1..=3).contains(&level) {
            self.error(format!("the level is {level}, and it must be 1, 2 or 3"));
        }
    }

    fn lesson(&mut self, lesson: Option<LessonRef>) {
        let Some(l) = lesson else { return };

        if !(1..=6).contains(&l.book) || l.lesson == 0 {
            self.error(format!("there is no book {} lesson {}", l.book, l.lesson));
        }
    }

    fn pattern(&mut self, what: &str, id: &str) {
        if self.patterns.as_ref().is_some_and(|p| !p.contains(id)) {
            self.error(format!("{what} names the pattern \"{id}\", which is not in patterns.json"));
        }
    }

    fn picture(&mut self, id: Option<&str>) {
        if let (Some(id), Some(pack)) = (id, &self.p.pictures)
            && !pack.pictures.contains_key(id)
        {
            self.error(format!("the picture \"{id}\" is not in pictures.json"));
        }
    }

    fn plain_word(&mut self, w: &str) {
        if w.trim().is_empty() {
            self.error("a word is empty");
        } else if let Some(lexicon) = &self.lexicon
            && lexicon.syllables(&Tok::new(w)).is_empty()
        {
            self.no_entry.insert(w.to_string());
        }
    }

    fn reading(&mut self, w: &str, zy: &str, py: &str, strict: bool) -> Option<Vec<Syl>> {
        let bopomofo = |s: &str| s.chars().any(|c| ('ㄅ'..='ㄩ').contains(&c));
        let han: Vec<char> = w.chars().filter(|c| is_han(*c)).collect();
        let z = parse_reading(w, zy).filter(|_| han.is_empty() || bopomofo(zy));
        let p = parse_reading(w, py).filter(|_| !bopomofo(py));
        if z.is_none() {
            self.error(format!("the zhuyin \"{zy}\" of {w} cannot be read"));
        }
        if p.is_none() {
            self.error(format!("the pinyin \"{py}\" of {w} cannot be read"));
        }
        let (z, p) = (z?, p?);
        if z.len() != p.len() || z.iter().zip(&p).any(|(a, b)| !a.same_sound(b)) {
            self.error(format!("the zhuyin \"{zy}\" and the pinyin \"{py}\" of {w} do not agree"));
            return None;
        }

        if z.len() != han.len() {
            let (n, m) = (z.len(), han.len());
            self.error(format!("the reading of {w} has {n} syllables for {m} characters"));
            return None;
        }
        for (c, s) in han.iter().zip(&z) {
            if (*c == '一' && s.tone != 1) || (*c == '不' && s.base == "bu" && s.tone != 4) {
                self.error(format!("{c} in {w} must have its dictionary tone, not {}", s.pinyin()));
            }
        }
        if strict && han.len() == w.chars().count() {
            let want = join(z.iter().map(Syl::zhuyin));
            if zy.replace("˙ㄦ", "ㄦ") != want.replace("˙ㄦ", "ㄦ") {
                self.error(format!("the zhuyin \"{zy}\" of {w} must be written \"{want}\""));
            }
            let want = join(p.iter().map(Syl::pinyin));
            if py.to_lowercase() != want && py.to_lowercase() != want.replace(" r", "r") {
                self.error(format!("the pinyin \"{py}\" of {w} must be written \"{want}\""));
            }
        }
        Some(z)
    }

    fn entry(&mut self, e: &LexEntry) {
        if e.w.trim().is_empty() {
            self.error("an entry has no word");
        }
        if e.en.trim().is_empty() {
            self.error(format!("{} has no gloss", e.w));
        }

        if SHAPE_PACKS.contains(&self.file) && !simplified_only(&e.w).is_empty() {
            self.error(format!("{} is written with a Simplified character", e.w));
        }
        self.reading(&e.w, &e.zy, &e.py, true);
    }

    fn toks(&mut self, what: &str, t: &[Tok]) {
        if t.is_empty() {
            self.error(format!("{what} is empty"));
        }
        for tok in t {
            let mark = |c: char| PUNCT.contains(c);

            if tok.is_punct() && !tok.w.chars().all(mark) {
                self.error(format!("{} in {what} has the role punct but is a word", tok.w));
            } else if !tok.is_punct() && tok.w.chars().any(mark) {
                self.error(format!("{} in {what} has punctuation in it", tok.w));
            }
        }
        for tok in t.iter().filter(|t| !t.is_punct()) {
            if tok.w.trim().is_empty() {
                self.error(format!("{what} has a word without text"));
                continue;
            }
            let complete = tok.zy.is_some() && tok.py.is_some() && tok.en.is_some();
            let entry = self.lexicon.as_ref().and_then(|l| l.get(&tok.w)).cloned();
            if entry.is_none() && self.lexicon.is_some() && !complete {
                self.error(format!("{} in {what} is not in the lexicon and does not carry its own zy, py and en", tok.w));
            }
            if tok.zy.is_some() != tok.py.is_some() {
                self.error(format!("{} in {what} must carry both zy and py, or neither", tok.w));
            } else if let (Some(zy), Some(py)) = (&tok.zy, &tok.py) {
                self.reading(&tok.w, zy, py, true);
            }
        }
    }

    fn accepted(&mut self, what: &str, accept: &[String], show: &[Tok]) {
        if accept.is_empty() {
            self.error(format!("{what} is empty"));
        }
        self.unique("accepted answer", accept.iter().map(String::as_str));
        for a in accept {
            if strip(a) != *a {
                self.error(format!("the accepted answer \"{a}\" has punctuation or spaces"));
            }
        }
        let shown = bare(show);
        if !accept.contains(&shown) {
            self.error(format!("the shown answer \"{shown}\" is not in {what}"));
        }
    }

    fn lexicon(&mut self) {
        let Some(entries) = &self.p.lexicon else {
            return;
        };
        self.open("lexicon.json");
        self.unique("word", entries.iter().map(|e| e.w.as_str()));
        for e in entries {
            self.at(&e.w);
            self.entry(e);
        }
    }

    fn vocab(&mut self) {
        let Some(pack) = &self.p.vocab else { return };
        self.open("vocab.json");
        self.unique("id", pack.items.iter().map(|i| i.id.as_str()));
        for i in &pack.items {
            self.at(&i.id);
            self.reading(&i.hanzi, &i.zhuyin, &i.pinyin, false);
            if i.gloss.trim().is_empty() {
                self.error("the gloss is empty");
            }
        }
    }

    fn read_and_told(&mut self, w: &str, py: &str, en: &str) {
        const LONGEST_MEANING: usize = 30;
        match parse_reading(w, py) {
            Some(syl) if syl.len() == w.chars().filter(|c| is_han(*c)).count() => {
                let zy = join(syl.iter().map(Syl::zhuyin));
                self.reading(w, &zy, py, false);
            }
            _ => self.error(format!("the pinyin \"{py}\" of {w} cannot be read")),
        }
        let n = en.chars().count();
        if en.trim() != en || !(1..=LONGEST_MEANING).contains(&n) {
            self.error(format!("the meaning has {n} letters or a space at its end"));
        }
    }

    fn painted(&mut self) {
        let Some(pack) = &self.p.book1 else { return };
        self.open("book1.json");
        let all: Vec<&BookPicture> = pack.lessons.iter().flat_map(|l| &l.pictures).collect();
        self.unique("picture", all.iter().map(|p| p.id.as_str()));
        self.unique("word of a picture", all.iter().map(|p| p.w.as_str()));
        for p in all {
            self.at(&p.id);
            self.read_and_told(&p.w, &p.py, &p.en);
            if p.alt.trim().is_empty() || p.set.trim().is_empty() {
                self.error("the description or the set of the picture is empty");
            }
            if !p.parts.is_empty() && p.parts.concat() != p.w {
                self.error(format!("its parts give {}", p.parts.concat()));
            }
            if self.p.painted.as_ref().is_some_and(|files| !files.contains(&p.id)) {
                self.error(format!("the picture has no file painted/{}.json", p.id));
            }
        }
        self.close();
    }

    fn book(&mut self) {
        let Some(pack) = &self.p.book1 else { return };
        self.open("book1.json");
        let taught: BTreeSet<&str> = pack.lessons.iter().flat_map(|l| &l.words).map(|w| w.w.as_str()).collect();
        for w in pack.near.iter().flatten().filter(|w| !taught.contains(w.as_str())) {
            self.at(w);
            self.error("is in the list of near words and in no lesson");
        }
        self.unique("lesson", pack.lessons.iter().map(|l| l.title.as_str()));
        for l in &pack.lessons {
            self.at(&format!("lesson {}", l.lesson));
            self.lesson(Some(LessonRef { book: pack.book, lesson: l.lesson }));
            if l.title.trim().is_empty() || l.goal.trim().is_empty() {
                self.error("the title or the goal is empty");
            }
            self.unique("word", l.words.iter().map(|w| w.w.as_str()));
            self.unique("meaning", l.words.iter().map(|w| w.en.as_str()));
            for w in &l.words {
                self.at(&w.w);
                self.read_and_told(&w.w, &w.py, &w.en);
                if !w.parts.is_empty() && w.parts.concat() != w.w {
                    self.error(format!("its parts give {}", w.parts.concat()));
                }
                if w.audio.is_empty() {
                    self.error("there is no recording");
                }
            }
        }
    }

    fn sentences(&mut self) {
        let Some(pack) = &self.p.sentences else {
            return;
        };
        self.open("sentences.json");
        let ids = pack.sentences.iter().map(|s| s.id.as_str());
        self.unique("id", ids.chain(pack.passages.iter().map(|p| p.id.as_str())));
        let mut topics = BTreeSet::new();
        for s in &pack.sentences {
            self.at(&s.id);
            self.toks("t", &s.t);
            for t in s.t.iter().filter(|t| !t.is_punct() && t.r.is_none()) {
                self.error(format!("{} has no role", t.w));
            }
            self.level(s.level);
            self.marks("blank", &s.blank, &s.t);
            self.orders(s);
            self.unique("extra word", s.extra.iter().map(String::as_str));
            s.extra.iter().for_each(|w| self.plain_word(w));
            if s.keys.iter().any(Vec::is_empty) {
                self.error("a list in keys is empty");
            }
            let (shown, en) = (text(&s.t), s.en.to_lowercase());
            for k in s.keys.iter().filter(|k| !k.is_empty()) {
                let found = |v: &String| shown.contains(v) || en.contains(&v.to_lowercase());
                if !k.iter().any(found) {
                    self.error(format!("the sentence has none of its key words {}", join(k)));
                }
            }
            if let Some(known) = &self.patterns {
                topics.extend(s.tags.iter().filter(|t| !known.contains(t.as_str())).cloned());
            }
        }
        for p in &pack.passages {
            self.at(&p.id);
            self.level(p.level);
            self.count("lines", p.lines.len(), 3..=5);
            p.lines.iter().for_each(|l| self.toks("a line", &l.t));
        }
        self.id.clear();
        self.unique("word in senses", pack.senses.iter().map(|s| s.w.as_str()));
        for s in &pack.senses {
            self.at(&s.w);
            self.options(s.senses.iter().map(String::as_str), 0);
            self.count("uses", s.uses.len(), 3..=5);
            for u in &s.uses {
                self.toks("a use", &u.t);
                self.index("sense", u.sense, s.senses.len());
                if !bare(&u.t).contains(&s.w) {
                    self.error(format!("the use \"{}\" does not contain {}", text(&u.t), s.w));
                }
            }
        }
        self.close();
        if !topics.is_empty() {
            self.warn(format!("tags that are not pattern ids: {}", join(topics)));
        }
    }

    fn orders(&mut self, s: &Sentence) {
        let words = s.words();
        let mut seen: Vec<Vec<&str>> = vec![words.iter().map(|t| t.w.as_str()).collect()];
        for order in &s.orders {
            let mut sorted = order.clone();
            sorted.sort_unstable();
            if !sorted.iter().copied().eq(0..words.len()) {
                let last = words.len().saturating_sub(1);
                self.error(format!("the order {order:?} must hold every number from 0 to {last} once"));
                continue;
            }
            let spelled: Vec<&str> = order.iter().map(|i| words[*i].w.as_str()).collect();
            if seen.contains(&spelled) {
                self.error(format!("the order {order:?} gives the same sentence as another order"));
            }
            seen.push(spelled);
        }
    }

    fn stories(&mut self) {
        let Some(pack) = &self.p.stories else { return };
        self.open("stories.json");
        let ids = pack.stories.iter().map(|s| s.id.as_str());
        self.unique("id", ids.chain(pack.paragraphs.iter().map(|p| p.id.as_str())));
        let vocab: Option<BTreeSet<&str>> = self.p.vocab.as_ref().map(|v| v.items.iter().map(|i| i.hanzi.as_str()).collect());
        for s in &pack.stories {
            self.at(&s.id);
            self.toks("title", &s.title);
            self.level(s.level);
            if s.source != "original" {
                self.error(format!("the source is \"{}\", and it must be \"original\"", s.source));
            }
            if s.lines.is_empty() {
                self.error("the story has no lines");
            }
            s.lines.iter().for_each(|l| self.toks("a line", &l.t));
            self.count("questions", s.questions.len(), 2..=3);
            for q in &s.questions {
                self.toks("a question", &q.q);
                q.options.iter().for_each(|o| self.toks("an option", &o.t));
                let options: Vec<String> = q.options.iter().map(|o| bare(&o.t)).collect();
                self.options(options.iter().map(String::as_str), q.answer);
            }
            self.count("statements", s.statements.len(), 1..=usize::MAX);
            let mut outside = BTreeSet::new();
            for st in &s.statements {
                self.toks("a statement", &st.t);
                if let Some(vocab) = &vocab {
                    let words = st.t.iter().filter(|t| !t.is_punct()).map(|t| t.w.as_str());
                    outside.extend(words.filter(|w| !vocab.contains(w)));
                }
            }
            if !outside.is_empty() {
                self.error(format!("words in statements that are not in vocab.json: {}", join(outside)));
            }
            self.count("events", s.events.len(), 4..=6);
            for e in &s.events {
                self.toks("an event", &e.t);
                self.picture(e.picture.as_deref());
            }
        }
        for p in &pack.paragraphs {
            self.at(&p.id);
            self.level(p.level);
            self.count("lines", p.lines.len(), 4..=6);
            p.lines.iter().for_each(|l| self.toks("a line", &l.t));
        }
    }

    fn pattern_pack(&mut self) {
        let Some(pack) = &self.p.patterns else { return };
        self.open("patterns.json");
        self.unique("id", pack.patterns.iter().map(|p| p.id.as_str()));
        for p in &pack.patterns {
            self.at(&p.id);
            self.count("wrong_rules", p.wrong_rules.len(), 3..=3);
            let rules = p.wrong_rules.iter().chain([&p.rule]);
            self.unique("rule", rules.map(String::as_str));
            self.count("examples", p.examples.len(), 4..=6);
            for e in &p.examples {
                self.toks("an example", &e.t);
                if e.slot.len() != e.t.len() {
                    let (n, m, shown) = (e.slot.len(), e.t.len(), text(&e.t));
                    self.error(format!("slot has {n} places for the {m} words of \"{shown}\""));
                }
                for i in e.slot.iter().flatten() {
                    self.index("slot", *i, p.slots.len());
                }
            }
            p.needs.iter().for_each(|n| self.pattern("needs", n));
            for other in &p.contrast {
                self.pattern("contrast", other);
                if *other == p.id {
                    self.error("contrast names the pattern itself");
                }
            }
            self.lesson(p.lesson);
        }
        self.id.clear();
        let graph = pack.patterns.iter().map(|p| (p.id.clone(), p.needs.clone())).collect();
        for c in cycles(&graph) {
            self.error(format!("the needs of these patterns form a circle: {}", c.join(" → ")));
        }
    }

    fn grammar(&mut self) {
        let Some(g) = &self.p.grammar else { return };
        self.open("grammar.json");
        macro_rules! ids {
            ($($list:ident),*) => {
                $(self.unique("id", g.$list.iter().map(|x| x.id.as_str()));)*
            };
        }
        ids!(cues, particles, transforms, combines, timeline, contrasts, mixed, judge, fix, faded);
        ids!(skills);
        for c in &g.cues {
            self.at(&c.id);
            self.pattern("pattern", &c.pattern);
            self.toks("t", &c.t);
            self.options(c.options.iter().map(String::as_str), c.answer);
            self.marks("cue", &c.cue, &c.t);
        }
        for p in &g.particles {
            self.at(&p.id);
            self.toks("t", &p.t);
            self.gaps(&p.gaps, p.t.len());
            self.unique("particle", p.others.iter().chain([&p.particle]).map(String::as_str));
        }
        for t in &g.transforms {
            self.at(&t.id);
            self.toks("from", &t.from);
            self.toks("show", &t.show);
            self.accepted("accept", &t.accept, &t.show);
        }
        for c in &g.combines {
            self.at(&c.id);
            self.toks("a", &c.a);
            self.toks("b", &c.b);
            self.toks("show", &c.show);
            self.count("words in pair", c.pair.len(), 2..=2);
            self.accepted("accept", &c.accept, &c.show);
        }
        for i in &g.timeline {
            self.at(&i.id);
            self.toks("t", &i.t);
            self.marks("blank", &i.blank, &i.t);
            let hidden: String = i.blank.iter().filter_map(|b| i.t.get(*b)).map(|t| &*t.w).collect();
            if hidden != strip(&i.marker) {
                self.error(format!("blank hides \"{hidden}\", but the marker is {}", i.marker));
            }
        }
        for c in &g.contrasts {
            self.at(&c.id);
            self.toks("a", &c.a);
            self.toks("b", &c.b);
            self.options(c.options.iter().map(String::as_str), c.answer);
        }
        for m in &g.mixed {
            self.at(&m.id);
            self.pattern("pattern", &m.pattern);
            self.blank_item(&m.t, m.blank, &m.options, m.answer);
        }
        for s in &g.skills {
            self.at(&s.id);
            self.pattern("pattern", &s.pattern);
            self.blank_item(&s.t, s.blank, &s.options, s.answer);
            self.count("hints", s.hints.len(), 3..=3);
        }
        for j in &g.judge {
            self.at(&j.id);
            self.toks("t", &j.t);
            if j.ok {
                if !j.error.is_empty() || !j.fix.is_empty() {
                    self.error("the sentence is marked correct but has an error or a fix");
                }
            } else {
                if j.error.trim().is_empty() {
                    self.error("the sentence is marked wrong but its error has no name");
                }
                self.toks("show", &j.show);
                self.accepted("fix", &j.fix, &j.show);
                if j.fix.contains(&bare(&j.t)) {
                    self.error("the wrong sentence is itself in fix");
                }
            }
        }
        for f in &g.fix {
            self.at(&f.id);
            self.toks("t", &f.t);
            self.marks("at", &f.errors.iter().map(|e| e.at).collect::<Vec<_>>(), &f.t);
            for e in &f.errors {
                if e.accept.is_empty() {
                    self.error(format!("the error at {} has no accepted replacement", e.at));
                }
                for a in &e.accept {
                    if strip(a) != *a {
                        self.error(format!("the accepted answer \"{a}\" has punctuation or spaces"));
                    }
                    if f.t.get(e.at).is_some_and(|t| t.w == *a) {
                        self.error(format!("the wrong word {a} is accepted as its own replacement"));
                    }
                }
            }
        }
        for f in &g.faded {
            self.at(&f.id);
            self.pattern("pattern", &f.pattern);
            self.count("items", f.items.len(), 5..=usize::MAX);
            if f.rule.trim().is_empty() {
                self.error("the rule is missing");
            }
            self.count("column heads", f.heads.iter().filter(|h| !h.trim().is_empty()).count(), 4..=4);
            let told = f.items.first().map_or(0, |i| i.steps.iter().filter(|s| !s.en.trim().is_empty()).count());
            self.count("parts of the example with a meaning", told, 3..=4);
            for i in &f.items {
                self.toks("t", &i.t);
                if i.steps.len() != 4 {
                    self.error(format!("\"{}\" has {} steps, and the table has four columns", i.goal, i.steps.len()));
                }
                for s in &i.steps {
                    self.toks("add", &s.add);
                    self.count("wrong choices in a step", s.wrong.len(), 2..=2);
                    let right = text(&s.add);
                    self.unique("choice", s.wrong.iter().chain([&right]).map(String::as_str));
                }
            }
        }
        if let Some(c) = &g.complements {
            self.at("complements");
            self.complements(c);
        }
        self.close();
    }

    fn gaps(&mut self, gaps: &[usize], words: usize) {
        if gaps.is_empty() {
            self.error("gaps is empty");
        }
        for (n, g) in gaps.iter().enumerate() {
            if *g > words {
                self.error(format!("gap {g} is outside a sentence of {words} words"));
            }
            if gaps[..n].contains(g) {
                self.error(format!("gaps holds {g} twice"));
            }
        }
    }

    fn blank_item(&mut self, t: &[Tok], blank: usize, options: &[String], answer: usize) {
        self.toks("t", t);
        self.marks("blank", &[blank], t);
        self.options(options.iter().map(String::as_str), answer);
        if let (Some(hidden), Some(right)) = (t.get(blank), options.get(answer))
            && hidden.w != *right
        {
            self.error(format!("the answer is {right}, but the sentence has {} there", hidden.w));
        }
    }

    fn complements(&mut self, c: &Complements) {
        self.unique("verb", c.verbs.iter().map(|v| v.w.as_str()));
        self.unique("ending", c.endings.iter().map(|e| e.w.as_str()));
        c.verbs.iter().for_each(|v| self.plain_word(&v.w));
        for e in &c.endings {
            self.plain_word(&e.w);
            if !["resultative", "directional"].contains(&e.kind.as_str()) {
                self.error(format!("the ending {} has the unknown kind \"{}\"", e.w, e.kind));
            }
        }
        let mut tiles: BTreeSet<&str> = ["得", "不"].into();
        tiles.extend(c.verbs.iter().map(|v| v.w.as_str()));
        tiles.extend(c.endings.iter().map(|e| e.w.as_str()));
        for t in &c.targets {
            let form = t.parts.concat();
            if !["potential", "resultative", "directional"].contains(&t.kind.as_str()) {
                self.error(format!("{form} has the unknown kind \"{}\"", t.kind));
            }
            for part in t.parts.iter().filter(|p| !tiles.contains(p.as_str())) {
                self.error(format!("{part} in {form} is neither a verb nor an ending of this pack"));
            }
            self.toks("example", &t.example);
            if c.wrong.iter().any(|w| w.parts == t.parts) {
                self.error(format!("{form} is listed as right and as wrong"));
            }
        }
    }

    fn drills(&mut self) {
        let Some(d) = &self.p.drills else { return };
        self.open("drills.json");
        self.unique("id", d.substitution.iter().map(|x| x.id.as_str()));
        self.unique("id", d.expansion.iter().map(|x| x.id.as_str()));
        self.unique("id", d.qa.iter().map(|x| x.id.as_str()));
        self.unique("id", d.sorts.iter().map(|x| x.id.as_str()));
        self.unique("id", d.explorers.iter().map(|x| x.id.as_str()));
        for s in &d.substitution {
            self.at(&s.id);
            self.toks("t", &s.t);
            self.marks("slot", &[s.slot], &s.t);
            self.unique("cue", s.cues.iter().map(|c| c.w.as_str()));
            for c in &s.cues {
                self.plain_word(&c.w);
                self.picture(c.picture.as_deref());
            }
        }
        for e in &d.expansion {
            self.at(&e.id);
            self.toks("base", &e.base);
            let mut before = &e.base;
            for s in &e.steps {
                self.toks("add", std::slice::from_ref(&s.add));
                self.toks("t", &s.t);
                let spelled = |t: &[Tok]| -> Vec<String> { t.iter().filter(|t| !t.is_punct()).map(|t| t.w.clone()).collect() };

                let (old, new) = (spelled(before), bare(&s.t));
                self.gaps(&s.gaps, old.len());
                let reached = s
                    .gaps
                    .iter()
                    .filter(|g| **g <= old.len())
                    .any(|g| format!("{}{}{}", old[..*g].concat(), s.add.w, old[*g..].concat()) == new);
                if !reached {
                    let (w, shown) = (&s.add.w, text(&s.t));
                    self.error(format!("adding {w} at one of the gaps does not give \"{shown}\""));
                }
                before = &s.t;
            }
        }
        for q in &d.qa {
            self.at(&q.id);
            self.toks("q", &q.q);
            self.toks("show", &q.show);
            self.accepted("accept", &q.accept, &q.show);
            for a in q.accept.iter().filter(|a| !a.contains(&strip(&q.cue))) {
                self.error(format!("the accepted answer \"{a}\" does not contain {}", q.cue));
            }
        }
        self.at("slots");
        let m = &d.slots;
        let places: BTreeSet<&str> = m.places.iter().map(|p| p.w.as_str()).collect();
        for (what, list) in [("subject", &m.subjects), ("time", &m.times), ("place", &m.places)] {
            self.unique(what, list.iter().map(|w| w.w.as_str()));
            list.iter().for_each(|w| self.plain_word(&w.w));
        }
        self.unique("verb", m.verbs.iter().map(|v| v.w.as_str()));
        for v in &m.verbs {
            self.plain_word(&v.w);
            self.unique("object", v.objects.iter().map(|o| o.w.as_str()));
            v.objects.iter().for_each(|o| self.plain_word(&o.w));
            for p in v.places.iter().filter(|p| !places.contains(p.as_str())) {
                self.error(format!("the place {p} of {} is not in places", v.w));
            }
        }
        for s in &d.sorts {
            self.at(&s.id);
            self.unique("group", s.groups.iter().map(|g| g.id.as_str()));
            for c in &s.cards {
                self.toks("a card", &c.t);
                if !s.groups.iter().any(|g| g.id == c.group) {
                    let shown = text(&c.t);
                    self.error(format!("\"{shown}\" belongs to the unknown group \"{}\"", c.group));
                }
            }
            for g in s.groups.iter().filter(|g| !s.cards.iter().any(|c| c.group == g.id)) {
                self.error(format!("the group \"{}\" has no cards", g.id));
            }
        }
        for e in &d.explorers {
            self.at(&e.id);
            self.explorer(e);
        }
        self.close();
    }

    fn explorer(&mut self, e: &Explorer) {
        for c in &e.controls {
            self.unique("option", c.options.iter().map(String::as_str));
        }
        let mut seen = BTreeSet::new();
        for v in &e.views {
            self.toks("a view", &v.t);
            if v.set.len() != e.controls.len() {
                let (n, m) = (v.set.len(), e.controls.len());
                self.error(format!("set {:?} has {n} numbers for {m} controls", v.set));
                continue;
            }
            let mut inside = true;
            for (i, c) in v.set.iter().zip(&e.controls) {
                inside &= self.index("set", *i, c.options.len());
            }
            if inside && !seen.insert(&v.set) {
                self.error(format!("set {:?} has more than one view", v.set));
            }
        }
        let all: usize = e.controls.iter().map(|c| c.options.len()).product();
        if seen.len() != all {
            let n = seen.len();
            self.error(format!("{n} of {all} combinations of the controls have a view"));
        }
    }

    fn classifiers(&mut self) {
        let Some(pack) = &self.p.classifiers else {
            return;
        };
        self.open("classifiers.json");
        let known: BTreeSet<&str> = pack.classifiers.iter().map(|c| c.w.as_str()).collect();
        self.unique("measure word", pack.classifiers.iter().map(|c| c.w.as_str()));
        self.unique("noun", pack.nouns.iter().map(|n| n.w.as_str()));
        pack.classifiers.iter().for_each(|c| self.plain_word(&c.w));
        for n in &pack.nouns {
            self.at(&n.w);
            self.plain_word(&n.w);
            self.count("measure words in accept", n.accept.len(), 1..=usize::MAX);
            self.unique("measure word", n.accept.iter().map(String::as_str));
            for a in n.accept.iter().filter(|a| !known.contains(a.as_str())) {
                self.error(format!("the measure word {a} is not in classifiers"));
            }
            self.picture(n.picture.as_deref());
        }
        self.close();
    }

    fn collocations(&mut self) {
        let Some(pack) = &self.p.collocations else {
            return;
        };
        self.open("collocations.json");
        self.unique("verb", pack.verbs.iter().map(|v| v.v.as_str()));
        for v in &pack.verbs {
            self.at(&v.v);
            self.plain_word(&v.v);
            self.count("objects", v.objects.len(), 1..=usize::MAX);
            self.unique("object", v.objects.iter().map(|o| o.w.as_str()));
            for o in &v.objects {
                self.plain_word(&o.w);
                if let Some(s) = &o.split {
                    self.toks("split", &s.t);
                }
                if v.wrong.contains_key(&o.w) {
                    self.error(format!("{} is listed as an object and as wrong", o.w));
                }
            }
        }
        self.close();
    }

    fn scenes(&mut self) {
        let Some(pack) = &self.p.scenes else { return };
        self.open("scenes.json");
        self.unique("id", pack.scenes.iter().map(|s| s.id.as_str()));
        for s in &pack.scenes {
            self.at(&s.id);
            self.toks("title", &s.title);
            self.scene(s);
        }
    }

    fn scene(&mut self, s: &Scene) {
        if !s.nodes.contains_key(&s.start) {
            self.error(format!("the start \"{}\" is not a node", s.start));
            return;
        }
        for (name, n) in &s.nodes {
            self.toks(&format!("node {name}"), &n.t);
            match (n.choices.is_empty(), n.ending.is_some()) {
                (true, false) => self.error(format!("node {name} has no choices and no ending")),
                (false, true) => self.error(format!("node {name} has an ending and also choices")),
                _ => {}
            }
            let said: Vec<String> = n.choices.iter().map(|c| bare(&c.t)).collect();
            self.unique("choice", said.iter().map(String::as_str));
            for c in &n.choices {
                self.toks(&format!("a choice of node {name}"), &c.t);
                if !s.nodes.contains_key(&c.to) {
                    self.error(format!("a choice of node {name} leads to \"{}\", which is not a node", c.to));
                }
            }
        }
        let mut reached: BTreeSet<&str> = BTreeSet::new();
        let mut open = vec![s.start.as_str()];
        while let Some(name) = open.pop() {
            if let Some(n) = s.nodes.get(name)
                && reached.insert(name)
            {
                open.extend(n.choices.iter().map(|c| c.to.as_str()));
            }
        }

        let mut ends: BTreeSet<&str> = s.nodes.iter().filter(|(_, n)| n.choices.is_empty()).map(|(k, _)| k.as_str()).collect();
        loop {
            let more: Vec<&str> = s
                .nodes
                .iter()
                .filter(|(k, _)| !ends.contains(k.as_str()))
                .filter(|(_, n)| n.choices.iter().any(|c| ends.contains(c.to.as_str())))
                .map(|(k, _)| k.as_str())
                .collect();
            if more.is_empty() {
                break;
            }
            ends.extend(more);
        }
        for name in s.nodes.keys().map(String::as_str) {
            if !reached.contains(name) {
                self.error(format!("node {name} cannot be reached from the start"));
            } else if !ends.contains(name) {
                self.error(format!("no ending can be reached from node {name}"));
            }
        }
    }

    fn sounds(&mut self) {
        let Some(pack) = &self.p.sounds else { return };
        self.open("sounds.json");
        self.unique("id", pack.minimal.iter().map(|m| m.id.as_str()));
        self.unique("word in pairs", pack.pairs.iter().map(|p| p.w.as_str()));
        for m in &pack.minimal {
            self.at(&m.id);
            self.entry(&m.a);
            self.entry(&m.b);
            let bases = |e: &LexEntry| -> Option<Vec<String>> { Some(parse_reading(&e.w, &e.zy)?.into_iter().map(|s| s.base).collect()) };
            if let (Some(a), Some(b)) = (bases(&m.a), bases(&m.b))
                && (a == b) != (m.contrast == "tone")
            {
                let (a, b, what) = (&m.a.py, &m.b.py, &m.contrast);
                self.error(format!("{a} and {b} do not show the contrast \"{what}\""));
            }
            if m.a.zy == m.b.zy {
                self.error("both words have the same reading");
            }
        }
        let mut covered = BTreeSet::new();
        for p in &pack.pairs {
            self.at(&p.w);
            let Some(syls) = self.reading(&p.w, &p.zy, &p.py, true) else {
                continue;
            };
            self.count("syllables", syls.len(), 2..=2);
            let tones: Vec<u8> = syls.iter().map(|s| s.tone).collect();
            if tones != p.citation {
                let given = &p.citation;
                self.error(format!("citation is {given:?}, but the reading has {tones:?}"));
            }
            let spoken: Vec<u8> = sandhi::apply(&[(p.w.clone(), syls)]).iter().map(|s| s.spoken).collect();
            if spoken != p.spoken {
                let given = &p.spoken;
                self.error(format!("spoken is {given:?}, but the tone rules give {spoken:?}"));
            }
            covered.insert(tones);
        }
        self.id.clear();
        let missing: Vec<String> = (1..=4)
            .flat_map(|a| (1..=5).map(move |b| vec![a, b]))
            .filter(|t| !covered.contains(t))
            .map(|t| format!("{}+{}", t[0], t[1]))
            .collect();
        if !missing.is_empty() {
            self.error(format!("pairs has no word for the tones {}", missing.join(", ")));
        }
    }

    fn components(&mut self) {
        let Some(pack) = &self.p.components else {
            return;
        };
        self.open("components.json");
        self.unique("part", pack.parts.iter().map(|p| p.c.as_str()));
        self.unique("character", pack.chars.iter().map(|c| c.c.as_str()));

        let mut whole: BTreeMap<&str, &str> = BTreeMap::new();
        for p in &pack.parts {
            whole.insert(&p.c, &p.c);
            for f in &p.forms {
                whole.insert(f, &p.c);
            }
        }
        for p in &pack.parts {
            self.at(&p.c);

            if !p.zy.is_empty() || !p.py.is_empty() {
                self.reading(&p.c, &p.zy, &p.py, true);
            }
        }
        let chars: BTreeSet<&str> = pack.chars.iter().map(|c| c.c.as_str()).collect();
        for c in &pack.chars {
            self.at(&c.c);
            self.reading(&c.c, &c.zy, &c.py, true);
            self.radical(&c.radical);
            for p in &c.parts {
                if !whole.contains_key(p.c.as_str()) && !chars.contains(p.c.as_str()) {
                    self.warn(format!("the part {} is not in parts or chars", p.c));
                }
            }
        }
        self.id.clear();
        let name = |c: &str| whole.get(c).copied().unwrap_or(c).to_string();
        let graph = pack.chars.iter().map(|c| (name(&c.c), c.parts.iter().map(|p| name(&p.c)).collect())).collect();
        for c in cycles(&graph) {
            self.error(format!("these characters are parts of each other: {}", c.join(" → ")));
        }
        for s in &pack.series {
            self.at(&s.sound);
            let sound = self.reading(&s.sound, &s.zy, &s.py, true);
            for m in &s.members {
                let member = self.reading(&m.c, &m.zy, &m.py, true);
                if let (Some(a), Some(b)) = (&sound, &member)
                    && (a[0].base == b[0].base) != m.regular
                {
                    let (c, regular) = (&m.c, m.regular);
                    self.error(format!("regular is {regular} for {c}, which the readings contradict"));
                }
            }
        }
        for f in &pack.families {
            self.at(&f.part);
            f.members.iter().for_each(|m| self.entry(m));
        }
        for l in &pack.lookalikes {
            self.at(&join(l.members.iter().map(|m| &m.c)));
            self.unique("character", l.members.iter().map(|m| m.c.as_str()));
            for m in &l.members {
                self.reading(&m.c, &m.zy, &m.py, true);
            }
        }
        for w in &pack.words {
            self.at(&w.w);
            self.entry(w);
        }
    }

    fn radical(&mut self, r: &str) {
        let mut c = r.chars();
        if !(c.next().is_some_and(|c| kangxi(c).is_some()) && c.next().is_none()) {
            self.error(format!("\"{r}\" is not one of the 214 Kangxi radicals"));
        }
    }

    fn strokes(&mut self) {
        let p = self.p;
        let packs = [("strokes.json", p.strokes.as_ref()), ("strokes/", Some(&p.stroke_files))];
        for (file, pack) in packs {
            self.open(file);
            for (c, data) in pack.into_iter().flatten() {
                self.at(c);
                if !simplified_in(file, c).is_empty() {
                    self.error("this is a Simplified character");
                }
                let (n, m) = (data.strokes.len(), data.medians.len());
                if n == 0 || n != m {
                    self.error(format!("there are {n} outlines and {m} centre lines"));
                }
            }
        }
    }

    fn stroke_index(&mut self) {
        let (Some(index), Some(pack)) = (&self.p.stroke_index, &self.p.strokes) else {
            return;
        };
        self.open("strokes/index.json");
        let listed: String = match serde_json::from_str(index) {
            Ok(s) => s,
            Err(e) => return self.error(format!("is not one string: {e}")),
        };
        let listed: BTreeSet<String> = listed.chars().map(String::from).collect();
        let found: BTreeSet<String> = pack.keys().chain(self.p.stroke_files.keys()).cloned().collect();
        let differ: String = listed.symmetric_difference(&found).map(String::as_str).collect();
        if !differ.is_empty() {
            self.error(format!("the index and the stroke data do not agree about {differ}"));
        }
    }

    fn stroke_parts(&mut self) {
        let (Some(text), Some(pack)) = (&self.p.stroke_parts, &self.p.strokes) else { return };
        self.open("strokes/parts.json");
        let all: BTreeMap<String, String> = match serde_json::from_str(text) {
            Ok(all) => all,
            Err(e) => return self.error(format!("is not a list of characters with their components: {e}")),
        };
        for (c, of) in &all {
            let Some(data) = pack.get(c).or_else(|| self.p.stroke_files.get(c)) else {
                self.error(format!("{c} has components and no strokes"));
                continue;
            };
            let counts = of.split(' ').map(|w| w.trim_matches('-').trim_start_matches(|x: char| !x.is_ascii_digit()).parse::<usize>());
            match counts.sum::<Result<usize, _>>() {
                Ok(n) if n == data.strokes.len() => {}
                Ok(n) => self.error(format!("the components of {c} have {n} strokes, and {c} has {}", data.strokes.len())),
                Err(_) => self.error(format!("{of:?} does not say how many strokes each component of {c} has")),
            }
        }
    }

    fn drawn(&mut self, what: &str, c: &str, strokes: &[usize]) {
        let data = self.p.strokes.as_ref().and_then(|s| s.get(c));
        let Some(data) = data.or_else(|| self.p.stroke_files.get(c)) else {
            if self.p.strokes.is_some() || !self.p.stroke_files.is_empty() {
                self.error(format!("{c} in {what} has no stroke data"));
            }
            return;
        };
        for i in strokes {
            self.index(&format!("a stroke of {c} in {what}"), *i, data.strokes.len());
        }
    }

    fn writing(&mut self) {
        let Some(pack) = &self.p.writing else { return };
        self.open("writing.json");
        self.unique("character", pack.chars.iter().map(|c| c.w.as_str()));
        self.unique("id", pack.rules.iter().map(|r| r.id.as_str()));
        self.count("stroke types", pack.types.len(), 7..=7);
        self.count("strokes in eight", pack.eight.len(), 8..=8);
        for e in &pack.chars {
            self.at(&e.w);
            self.entry(e);
            self.drawn("chars", &e.w, &[]);
        }
        for r in &pack.rules {
            self.at(&r.id);
            for e in r.examples.iter().chain(&r.tests) {
                self.drawn("a rule", &e.c, &e.strokes);
            }
        }
        for t in pack.types.iter().chain(&pack.eight) {
            self.at(&t.id);
            self.reading(&t.w, &t.zy, &t.py, true);
            for (c, i) in &t.seen {
                self.drawn("seen", c, &[*i]);
            }
        }
        for r in &pack.region {
            self.at(&r.c);
            self.drawn("region", &r.c, &[]);
        }
        for c in &pack.carry {
            self.at(&c.part);
            for (c, strokes) in &c.inside {
                self.drawn("carry", c, strokes);
            }
        }
    }

    fn radicals(&mut self) {
        let Some(pack) = &self.p.radicals else { return };
        self.open("radicals.json");
        self.count("radicals", pack.radicals.len(), 214..=214);
        for (n, r) in (1..).zip(&pack.radicals) {
            self.at(&r.c);
            let own = r.c.chars().next().and_then(kangxi);
            if usize::from(r.n) != n || own != Some(r.n) {
                self.error(format!("number {} at place {n} is not this Kangxi radical", r.n));
            }
        }
        for (c, (n, _)) in &pack.chars {
            self.at(c);
            if !(1..=214).contains(n) {
                self.error(format!("the radical number {n} is not between 1 and 214"));
            }
        }
    }

    fn grammar_check(&mut self) {
        let Some(pack) = &self.p.checker else { return };
        self.open("checker.json");
        self.unique("id", pack.rules.iter().map(|r| r.id.as_str()));
        if let Err(faults) = ts_grammar::Checker::new(pack) {
            faults.lines().for_each(|f| self.error(f));
        }
    }

    fn pictures(&mut self) {
        let Some(pack) = &self.p.pictures else { return };
        self.open("pictures.json");
        self.unique("id", pack.prompts.iter().map(|p| p.id.as_str()));
        for (id, p) in &pack.pictures {
            self.at(id);
            if let Some(w) = &p.w {
                self.plain_word(w);
            }
            if p.alt.trim().is_empty() {
                self.error("the description is empty");
            }
            let svg = p.svg.trim();
            if !svg.starts_with("<svg") || !svg.ends_with("</svg>") || !svg.contains("viewBox=") {
                self.error("svg is not a complete <svg viewBox=…> element");
            }
            for bad in ["<script", "<image", "<foreignObject", "<text", "href=", "javascript:"] {
                if svg.contains(bad) {
                    self.error(format!("svg contains {bad}, and only shapes and paths are allowed"));
                }
            }
        }
        for p in &pack.prompts {
            self.at(&p.id);
            self.picture(Some(&p.picture));
            p.targets.iter().for_each(|w| self.plain_word(w));
            p.model.iter().for_each(|l| self.toks("model", &l.t));
        }
        self.close();
    }

    fn objects(&mut self) {
        let Some(pack) = &self.p.objects else { return };
        self.open("objects.json");
        let mut seen = BTreeMap::new();
        for o in &pack.objects {
            self.at(&o.w);
            self.reading(&o.w, &o.zy, &o.py, true);
            self.reading(&o.phrase, &o.phrase_zy, &o.phrase_py, true);
            if !o.phrase.ends_with(&o.w) || !o.phrase.contains(&o.mw) {
                let (phrase, mw) = (&o.phrase, &o.mw);
                self.error(format!("the phrase {phrase} does not hold the word and {mw}"));
            }
            if o.classes.is_empty() {
                self.error("classes is empty");
            }
            for c in &o.classes {
                if let Some(other) = seen.insert(*c, &o.w) {
                    self.error(format!("class {c} already belongs to {other}"));
                }
            }
        }
    }

    fn lessons(&mut self) {
        let Some(pack) = &self.p.lessons else { return };
        self.open("lessons.json");
        for hole in ["{book}", "{lesson}"] {
            if !pack.citation.contains(hole) {
                self.error(format!("the citation has no {hole}"));
            }
        }
        self.unique("id", pack.skills.iter().map(|s| s.id.as_str()));
        for s in &pack.skills {
            self.at(&s.id);
            self.lesson(s.lesson);
        }
    }
}

const KANGXI: &str = "一丨丶丿乙亅二亠人儿入八冂冖冫几凵刀力勹匕匚匸十卜卩厂厶又口囗土士夂夊夕大女子宀寸小尢尸屮山巛工己巾干幺广廴廾弋弓彐彡彳心戈戶手支攴文斗斤方无日曰月木欠止歹殳毋比毛氏气水火爪父爻爿片牙牛犬玄玉瓜瓦甘生用田疋疒癶白皮皿目矛矢石示禸禾穴立竹米糸缶网羊羽老而耒耳聿肉臣自至臼舌舛舟艮色艸虍虫血行衣襾見角言谷豆豕豸貝赤走足身車辛辰辵邑酉釆里金長門阜隶隹雨靑非面革韋韭音頁風飛食首香馬骨高髟鬥鬯鬲鬼魚鳥鹵鹿麥麻黃黍黑黹黽鼎鼓鼠鼻齊齒龍龜龠";

fn kangxi(c: char) -> Option<u8> {
    let c = if c == '青' { '靑' } else { c };
    (1..).zip(KANGXI.chars()).find(|(_, r)| *r == c).map(|(n, _)| n)
}

fn cycles(graph: &BTreeMap<String, Vec<String>>) -> Vec<Vec<String>> {
    fn visit<'g>(
        graph: &'g BTreeMap<String, Vec<String>>,
        at: &'g str,
        path: &mut Vec<&'g str>,
        done: &mut BTreeSet<&'g str>,
        out: &mut Vec<Vec<String>>,
    ) {
        if let Some(i) = path.iter().position(|p| *p == at) {
            out.push(path[i..].iter().chain([&at]).map(|s| s.to_string()).collect());
            return;
        }
        if done.contains(at) {
            return;
        }
        path.push(at);
        for next in graph.get(at).into_iter().flatten() {
            visit(graph, next, path, done, out);
        }
        path.pop();
        done.insert(at);
    }
    let mut out = Vec::new();
    let mut done = BTreeSet::new();
    for start in graph.keys() {
        visit(graph, start, &mut Vec::new(), &mut done, &mut out);
    }
    out
}

fn stats(p: &Packs) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    macro_rules! count {
        ($pack:ident: $($list:ident),*) => {
            if let Some(x) = &p.$pack {
                let parts = [$(format!("{} {}", x.$list.len(), stringify!($list))),*];
                out.push((stringify!($pack), parts.join(", ")));
            }
        };
    }
    if let Some(l) = &p.lexicon {
        out.push(("lexicon", format!("{} words", l.len())));
    }
    count!(vocab: items);
    count!(sentences: sentences, passages, senses);
    count!(stories: stories, paragraphs);
    count!(patterns: patterns);
    count!(grammar: cues, particles, transforms, combines, timeline, contrasts, mixed, judge, fix, faded, skills);
    count!(drills: substitution, expansion, qa, sorts, explorers);
    count!(classifiers: classifiers, nouns);
    count!(collocations: verbs);
    count!(scenes: scenes);
    count!(sounds: minimal, pairs);
    count!(components: parts, chars, series, families, lookalikes, words);
    if let Some(s) = &p.strokes {
        let more = p.stroke_files.len();
        out.push(("strokes", format!("{} characters, {more} files in strokes/", s.len())));
    }
    count!(writing: rules, types, eight, region, chars, carry);
    count!(radicals: radicals, chars);
    count!(pictures: pictures, prompts);
    count!(objects: objects);
    count!(lessons: skills);
    count!(book1: lessons);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    type Files = BTreeMap<String, Value>;

    fn entry(w: &str, zy: &str) -> Value {
        let syls = parse_reading(w, zy).unwrap();
        json!({"w": w, "zy": zy, "py": join(syls.iter().map(Syl::pinyin)), "en": "a word"})
    }

    fn good() -> Files {
        let words = [
            ("我", "ㄨㄛˇ"),
            ("你", "ㄋㄧˇ"),
            ("他", "ㄊㄚ"),
            ("去", "ㄑㄩˋ"),
            ("買", "ㄇㄞˇ"),
            ("書", "ㄕㄨ"),
            ("茶", "ㄔㄚˊ"),
            ("喝", "ㄏㄜ"),
            ("不", "ㄅㄨˋ"),
            ("了", "˙ㄌㄜ"),
            ("把", "ㄅㄚˇ"),
            ("明天", "ㄇㄧㄥˊ ㄊㄧㄢ"),
            ("一", "ㄧ"),
            ("本", "ㄅㄣˇ"),
            ("得", "˙ㄉㄜ"),
            ("完", "ㄨㄢˊ"),
            ("這兒", "ㄓㄜˋ ㄦ"),
        ];
        let lexicon: Vec<Value> = words.iter().map(|(w, z)| entry(w, z)).collect();
        let vocab: Vec<Value> = ["我", "去", "買", "書", "喝", "茶"]
            .iter()
            .map(|w| {
                let e = lexicon.iter().find(|e| e["w"] == *w).unwrap();
                json!({"id": w, "hanzi": w, "zhuyin": e["zy"], "pinyin": e["py"], "gloss": "x",
                       "measureWords": [], "tags": []})
            })
            .collect();
        let line = |t: Value| json!({"t": t, "en": "x"});
        let i_go = line(json!(["我", "去", "。"]));
        let i_buy = line(json!(["我", "買", "書", "。"]));
        let example = json!({"t": ["我", "把", "書"], "en": "x", "slot": [0, 1, null]});
        let pattern = |id: &str, needs: Value| {
            json!({"id": id, "name": id, "frame": "x", "en": "x", "rule": "right",
                   "slots": [{"label": "Subject"}, {"label": "把", "fixed": true}],
                   "wrong_rules": ["a", "b", "c"], "needs": needs, "contrast": [],
                   "examples": [example, example, example, example]})
        };
        let blank = json!({"id": "m1", "pattern": "ba", "scene": "x", "t": ["我", "喝", "茶"],
                           "blank": 1, "options": ["喝", "買"], "answer": 0, "en": "x", "why": "x"});
        let mut skill = blank.clone();
        skill["hints"] = json!(["1", "2", "3"]);
        let step = json!({"ask": "x", "add": ["我"], "en": "x", "wrong": ["你", "他"]});
        let faded = json!({"goal": "x", "steps": [step, step, step, step], "t": ["我", "去"]});
        let pairs = [
            ("今天", "ㄐㄧㄣ ㄊㄧㄢ"),
            ("中國", "ㄓㄨㄥ ㄍㄨㄛˊ"),
            ("鉛筆", "ㄑㄧㄢ ㄅㄧˇ"),
            ("商店", "ㄕㄤ ㄉㄧㄢˋ"),
            ("桌子", "ㄓㄨㄛ ˙ㄗ"),
            ("明天", "ㄇㄧㄥˊ ㄊㄧㄢ"),
            ("同學", "ㄊㄨㄥˊ ㄒㄩㄝˊ"),
            ("牛奶", "ㄋㄧㄡˊ ㄋㄞˇ"),
            ("學校", "ㄒㄩㄝˊ ㄒㄧㄠˋ"),
            ("孩子", "ㄏㄞˊ ˙ㄗ"),
            ("老師", "ㄌㄠˇ ㄕ"),
            ("美國", "ㄇㄟˇ ㄍㄨㄛˊ"),
            ("水果", "ㄕㄨㄟˇ ㄍㄨㄛˇ"),
            ("考試", "ㄎㄠˇ ㄕˋ"),
            ("椅子", "ㄧˇ ˙ㄗ"),
            ("大家", "ㄉㄚˋ ㄐㄧㄚ"),
            ("問題", "ㄨㄣˋ ㄊㄧˊ"),
            ("電影", "ㄉㄧㄢˋ ㄧㄥˇ"),
            ("再見", "ㄗㄞˋ ㄐㄧㄢˋ"),
            ("爸爸", "ㄅㄚˋ ˙ㄅㄚ"),
        ];
        let pairs: Vec<Value> = pairs
            .iter()
            .map(|(w, z)| {
                let mut e = entry(w, z);
                let tones: Vec<u8> = parse_reading(w, z).unwrap().iter().map(|s| s.tone).collect();
                e["spoken"] = if tones == [3, 3] { json!([2, 3]) } else { json!(tones) };
                e["citation"] = json!(tones);
                e
            })
            .collect();
        let shape = json!({"strokes": ["M0,0Z", "M1,1Z"], "medians": [[[0, 0]], [[1, 1]]]});
        let stroke_type = |id: usize| {
            json!({"id": id.to_string(), "w": "橫", "zy": "ㄏㄥˊ", "py": "héng", "en": "x", "tip": "x",
                   "model": {"outline": "", "median": []}, "seen": [["十", 0]]})
        };
        let character = |c: &str, zy: &str, parts: &[&str], radical: &str| {
            let mut e = entry(c, zy);
            let parts: Vec<Value> = parts.iter().map(|p| json!({"c": p, "role": "form", "note": "x"})).collect();
            e["c"] = e["w"].take();
            e["parts"] = json!(parts);
            e["ids"] = json!("");
            e["layout"] = json!("left-right");
            e["radical"] = json!(radical);
            e["rest"] = json!(0);
            e
        };
        let mut sound = character("青", "ㄑㄧㄥ", &[], "青");
        sound["regular"] = json!(true);
        let radicals: Vec<Value> =
            (1..).zip(KANGXI.chars()).map(|(n, c): (u8, char)| json!({"n": n, "c": c, "en": "x", "strokes": 1})).collect();
        let story = json!({
            "id": "s1", "title": ["買", "書"], "title_en": "x", "level": 1, "source": "original",
            "lines": [i_go, i_buy],
            "questions": [
                {"q": ["你", "去", "？"], "q_en": "x", "options": [i_go, i_buy], "answer": 1, "why": "x"},
                {"q": ["他", "去", "？"], "q_en": "x", "options": [i_go, i_buy], "answer": 0, "why": "x"}
            ],
            "statements": [{"t": ["我", "買", "書"], "en": "x", "truth": true, "why": "x"}],
            "events": [
                {"t": ["我", "去"], "en": "x", "picture": "cha"}, {"t": ["我", "買"], "en": "x"},
                {"t": ["我", "喝"], "en": "x"}, {"t": ["喝", "茶"], "en": "x"}
            ]
        });
        let node =
            |choices: Value, ending: Value| json!({"who": "x", "t": ["你", "去", "？"], "en": "x", "choices": choices, "ending": ending});
        let choice = |w: &str, to: &str| json!({"t": [w], "en": "x", "to": to});
        let packs = json!({
            "lexicon": lexicon,
            "vocab": {"version": 1, "source": "student", "items": vocab},
            "sentences": {"version": 1,
                "sentences": [{
                    "id": "a1", "en": "x", "level": 1, "orders": [[1, 0, 2, 3]], "blank": [3],
                    "extra": ["茶"], "keys": [["買", "buy"]], "tags": ["ba"],
                    "t": [{"w": "我", "r": "subject"}, {"w": "明天", "r": "time"},
                          {"w": "買", "r": "verb"}, {"w": "書", "r": "object"}, "。"]
                }],
                "passages": [{"id": "p1", "title_en": "x", "level": 1, "lines": [i_go, i_buy, i_go]}],
                "senses": [{"w": "去", "senses": ["go", "leave"], "uses": [
                    {"t": ["我", "去"], "en": "x", "sense": 0, "why": "x"},
                    {"t": ["你", "去"], "en": "x", "sense": 1, "why": "x"},
                    {"t": ["他", "去"], "en": "x", "sense": 1, "why": "x"}
                ]}]
            },
            "stories": {"version": 1, "stories": [story], "paragraphs": [
                {"id": "g1", "title_en": "x", "level": 1, "lines": [i_go, i_buy, i_go, i_buy]}
            ]},
            "patterns": {"version": 1, "patterns": [pattern("ba", json!([])), pattern("bei", json!(["ba"]))]},
            "grammar": {"version": 1,
                "cues": [{"id": "c1", "pattern": "ba", "t": ["我", "喝", "了", "茶"], "en": "x",
                          "question": "x", "options": ["done", "not done"], "answer": 0, "cue": [2], "why": "x"}],
                "particles": [{"id": "p1", "t": ["我", "喝", "茶"], "particle": "了", "gaps": [2, 3],
                               "others": ["得"], "en": "x", "why": "x"}],
                "transforms": [{"id": "t1", "kind": "bu", "from": ["我", "去", "。"], "from_en": "x",
                                "ask": "x", "accept": ["我不去"], "show": ["我", "不", "去", "。"],
                                "show_en": "x", "why": "x"}],
                "combines": [{"id": "k1", "a": ["我", "去"], "a_en": "x", "b": ["我", "買"], "b_en": "x",
                              "pair": ["一", "得"], "pair_en": "x", "accept": ["我去買"],
                              "show": ["我", "去", "買"], "show_en": "x", "why": "x"}],
                "timeline": [{"id": "l1", "scene": "x", "when": "past", "marker": "了",
                              "t": ["我", "去", "了", "。"], "blank": [2], "en": "x", "why": "x"}],
                "contrasts": [{"id": "n1", "focus": ["去"], "a": ["我", "去"], "a_en": "x",
                               "b": ["你", "去"], "b_en": "x", "options": ["a", "b"], "answer": 1, "model": "x"}],
                "mixed": [blank],
                "judge": [{"id": "j1", "t": ["我", "去"], "ok": true, "en": "x", "why": "x"},
                          {"id": "j2", "t": ["去", "我"], "ok": false, "en": "x", "error": "word order",
                           "fix": ["我去"], "show": ["我", "去", "。"], "why": "x"}],
                "fix": [{"id": "f1", "title_en": "x", "t": ["我", "喝", "書", "。"], "en": "x",
                         "errors": [{"at": 2, "accept": ["茶"], "kind": "x", "why": "x"}]}],
                "faded": [{"id": "d1", "pattern": "ba", "title": "x", "rule": "x", "heads": ["x", "x", "x", "x"],
                           "items": [faded, faded, faded, faded, faded]}],
                "skills": [skill],
                "complements": {
                    "verbs": [{"w": "喝", "en": "x"}], "endings": [{"w": "完", "en": "x", "kind": "resultative"}],
                    "targets": [{"kind": "potential", "parts": ["喝", "得", "完"], "en": "x",
                                 "example": ["我", "喝", "得", "完"], "example_en": "x"}],
                    "wrong": []}
            },
            "drills": {"version": 1,
                "substitution": [{"id": "u1", "t": ["我", "買", "書"], "en": "x", "slot": 2,
                                  "cues": [{"w": "茶", "picture": "cha", "en": "x"}]}],
                "expansion": [{"id": "e1", "base": ["我", "去", "。"], "base_en": "x",
                               "steps": [{"add": "明天", "t": ["我", "明天", "去", "。"], "en": "x",
                                          "gaps": [0, 1], "why": "x"}]}],
                "qa": [{"id": "q1", "kind": "ma", "q": ["你", "去", "？"], "q_en": "x", "cue": "不",
                        "accept": ["我不去", "不去"], "show": ["我", "不", "去", "。"], "show_en": "x"}],
                "slots": {"subjects": [{"w": "我", "en": "x"}], "times": [{"w": "明天", "en": "x"}],
                          "places": [{"w": "這兒", "en": "x"}],
                          "verbs": [{"w": "喝", "en": "x", "objects": [{"w": "茶", "en": "x"}], "places": ["這兒"]}]},
                "sorts": [{"id": "o1", "title": "x", "groups": [{"id": "g", "label": "x"}],
                           "cards": [{"t": ["我", "去"], "en": "x", "group": "g", "why": "x"}]}],
                "explorers": [{"id": "x1", "title": "x", "intro": "x",
                               "controls": [{"label": "x", "options": ["yes", "no"]}],
                               "views": [{"set": [0], "t": ["我", "去"], "en": "x", "note": "x"},
                                         {"set": [1], "t": ["我", "不", "去"], "en": "x", "note": "x"}]}]
            },
            "classifiers": {"version": 1, "classifiers": [{"w": "本", "shape": "bound", "en": "x"}],
                            "nouns": [{"w": "書", "en": "x", "accept": ["本"], "picture": "cha"}]},
            "collocations": {"version": 1, "verbs": [{"v": "喝", "en": "x", "why_not": "x",
                "objects": [{"w": "茶", "en": "x", "phrase_en": "x", "split": i_go}], "wrong": {"書": "x"}}]},
            "scenes": {"version": 1, "scenes": [{"id": "z1", "title": ["買", "書"], "title_en": "x",
                "place": "x", "goal": "x", "start": "a", "nodes": {
                    "a": node(json!([choice("去", "b"), choice("不", "a")]), json!(null)),
                    "b": node(json!([]), json!("x"))}}]},
            "sounds": {"version": 1, "pairs": pairs, "minimal": [
                {"id": "i1", "contrast": "tone", "a": entry("買", "ㄇㄞˇ"), "b": entry("賣", "ㄇㄞˋ")},
                {"id": "i2", "contrast": "zh / z", "a": entry("找", "ㄓㄠˇ"), "b": entry("早", "ㄗㄠˇ")}]},
            "components": {"version": 1,
                "parts": [{"c": "水", "en": "x", "zy": "ㄕㄨㄟˇ", "py": "shuǐ", "forms": ["氵"], "note": "x"},
                          {"c": "尔", "en": "x", "note": "x"}],
                "chars": [character("清", "ㄑㄧㄥ", &["氵", "青"], "水"), sound],
                "series": [{"sound": "青", "zy": "ㄑㄧㄥ", "py": "qīng", "en": "x", "members": [
                    {"c": "請", "zy": "ㄑㄧㄥˇ", "py": "qǐng", "en": "x", "regular": true},
                    {"c": "睛", "zy": "ㄐㄧㄥ", "py": "jīng", "en": "x", "regular": false}]}],
                "families": [{"part": "氵", "en": "x", "members": [entry("河", "ㄏㄜˊ")]}],
                "lookalikes": [{"members": [
                    {"c": "買", "zy": "ㄇㄞˇ", "py": "mǎi", "en": "x", "tip": "x"},
                    {"c": "賣", "zy": "ㄇㄞˋ", "py": "mài", "en": "x", "tip": "x"}]}],
                "words": [entry("清茶", "ㄑㄧㄥ ㄔㄚˊ")]},
            "strokes": {"十": shape},
            "writing": {"version": 1, "moe_url": "x", "chars": [entry("十", "ㄕˊ")],
                "rules": [{"id": "r1", "title": "x", "text": "x", "tests": [],
                           "examples": [{"c": "十", "strokes": [0, 1], "note": "x"}]}],
                "types": (0..7).map(stroke_type).collect::<Vec<_>>(),
                "eight": (0..8).map(stroke_type).collect::<Vec<_>>(),
                "region": [], "carry": [{"part": "十", "en": "x", "inside": [["十", [0]]]}]},
            "radicals": {"version": 1, "radicals": radicals, "chars": {"清": [85, 8]}},
            "checker": {"version": 1, "same": "臺台", "classes": [{"name": "num", "words": "一"}, {"name": "n", "words": "書 茶"},
                    {"name": "this", "words": ""}, {"name": "mk", "words": ""}, {"name": "m", "words": ""}, {"name": "adj", "words": ""},
                    {"name": "color", "words": ""}, {"name": "deg", "words": ""}, {"name": "loc", "words": ""}, {"name": "conj", "words": ""}],
                "measures": [], "parts": [], "words": "a:30 一 書 茶",
                "rules": [{"id": "measure-missing", "why": "A measure word belongs here.", "find": ["[ num n ]"]}]},
            "pictures": {"version": 1,
                "pictures": {"cha": {"w": "茶", "alt": "x", "svg": "<svg viewBox=\"0 0 1 1\"></svg>"}},
                "prompts": [{"id": "h1", "picture": "cha", "ask": "x", "targets": ["茶"], "model": [i_go]}]},
            "objects": {"version": 1, "model": "x", "objects": [{"classes": [1], "w": "書", "zy": "ㄕㄨ",
                "py": "shū", "en": "x", "mw": "本", "phrase": "一本書", "phrase_zy": "ㄧ ㄅㄣˇ ㄕㄨ",
                "phrase_py": "yī běn shū", "phrase_en": "x"}]},
            "book1": {"version": 1, "book": 1, "near": [["去", "來"]], "lessons": [
                {"lesson": 1, "title": "Going out", "goal": "Say where you go", "words": [
                    {"w": "去", "py": "qù", "en": "to go", "audio": [{"speaker": "a", "url": "audio/a.mp3"}]},
                    {"w": "來", "py": "lái", "en": "to come", "audio": [{"speaker": "a", "url": "audio/b.mp3"}]}],
                 "pictures": [{"id": "go", "w": "去", "py": "qù", "en": "to go", "set": "do", "alt": "x"}]}]},
            "lessons": {"version": 1, "citation": "Book {book}, lesson {lesson}", "notice": "x",
                "skills": [{"id": "k", "label": "x", "kind": "tones", "lesson": {"book": 1, "lesson": 15}}]}
        });
        serde_json::from_value(packs).unwrap()
    }

    fn run(files: &Files) -> Report {
        let mut report = Report::default();
        let text = files.iter().map(|(k, v)| (k.clone(), v.to_string())).collect();
        let packs = load(&text, &mut report);
        check(&packs, &mut report);
        report
    }

    fn lines(list: &[Problem]) -> Vec<String> {
        list.iter().map(|p| format!("{} [{}] {}", p.file, p.id, p.text)).collect()
    }

    #[test]
    fn recordings_must_be_files_of_the_packs() {
        let folder = std::env::temp_dir().join(format!("ts-packs-recordings-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("audio")).unwrap();
        std::fs::write(folder.join("audio/here.mp3"), b"x").unwrap();
        let vocab = json!({"version": 1, "source": "student", "items": [{"id": "1", "hanzi": "書", "zhuyin": "ㄕㄨ",
            "pinyin": "shū", "gloss": "book", "audio": [
                {"speaker": "a", "url": "audio/here.mp3"},
                {"speaker": "a", "url": "https://example.com/book.mp3"},
                {"speaker": "a", "url": "audio/gone.mp3"},
                {"speaker": "a", "url": "../audio/here.mp3"},
                {"speaker": "", "url": "audio/here.mp3"}]}]});
        let sentences = json!({"sentences": [{"id": "s1", "audio": [{"speaker": "a", "url": "audio/here.mp3"}]}],
            "passages": [{"id": "p1", "lines": [{"audio": [{"speaker": "a", "url": "audio/none.mp3"}]}]}]});
        let files = BTreeMap::from([("vocab".to_string(), vocab.to_string()), ("sentences".to_string(), sentences.to_string())]);
        let mut report = Report::default();
        recordings(&folder, &files, &mut report);
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(
            lines(&report.errors),
            [
                "sentences.json [p1] the recording audio/none.mp3 is not a file in packs/",
                "vocab.json [1] the recording audio/gone.mp3 is not a file in packs/",
                "vocab.json [1] the recording ../audio/here.mp3 is not a file in packs/",
                "vocab.json [1] a recording has no speaker",
            ]
        );
    }

    #[test]
    fn good_packs_have_no_problems() {
        let r = run(&good());
        assert_eq!(lines(&r.errors), [""; 0]);
        assert_eq!(lines(&r.warnings), [""; 0]);
    }

    #[test]
    fn each_broken_rule_is_reported() {
        let long = |v: &Value, n: usize| json!(vec![v.clone(); n]);
        let good = good();
        let at = |file: &str, path: &str| good[file].pointer(path).unwrap().clone();
        let cases: Vec<(&str, &str, Value, &str)> = vec![
            ("lexicon", "/0/zy", json!("ㄨㄛ?"), "[我] the zhuyin \"ㄨㄛ?\" of 我 cannot be read"),
            ("lexicon", "/0/py", json!("wo?"), "the pinyin \"wo?\" of 我 cannot be read"),
            ("lexicon", "/0/py", json!("wò"), "do not agree"),
            ("lexicon", "/0/w", json!("我們"), "has 1 syllables for 2 characters"),
            ("lexicon", "/0/en", json!(" "), "我 has no gloss"),
            ("lexicon", "/9/zy", json!("ㄌㄜ˙"), "must be written \"˙ㄌㄜ\""),
            ("lexicon", "/11/py", json!("míngtiān"), "must be written \"míng tiān\""),
            ("lexicon", "/12", json!({"w": "一", "zy": "ㄧˊ", "py": "yí", "en": "x"}), "dictionary tone"),
            ("lexicon", "/1", at("lexicon", "/0"), "the word \"我\" is used more than once"),
            ("lexicon", "/0/en", json!("这"), "lexicon.json [我] Simplified characters 这"),
            ("vocab", "/items/0/pinyin", json!("wǒ men"), "vocab.json [我] the zhuyin"),
            ("vocab", "/items/0/id", json!(3), "vocab.json [] does not have the expected shape"),
            ("sentences", "/sentences/0/t/1/w", json!("後天"), "[a1] 後天 in t is not in the lexicon"),
            ("sentences", "/sentences/0/t/1", json!({"w": "明天", "r": "time", "zy": "ㄇㄧㄥˊ ㄊㄧㄢ"}), "must carry both zy and py"),
            ("sentences", "/sentences/0/t/1", json!({"w": "明天", "r": "time", "zy": "ㄇㄧㄥˊ ㄊㄧㄢ", "py": "míng tián"}), "do not agree"),
            ("book1", "/lessons/0/words/0/py", json!("qù le"), "the pinyin \"qù le\" of 去 cannot be read"),
            ("book1", "/lessons/0/words/0/en", json!("to come"), "the meaning \"to come\" is used more than once"),
            ("book1", "/lessons/0/words/0/en", json!("to go somewhere that is far away"), "the meaning has 32 letters"),
            ("book1", "/lessons/0/words/0/audio", json!([]), "there is no recording"),
            ("book1", "/lessons/0/words/0/parts", json!(["去", "了"]), "its parts give 去了"),
            ("book1", "/lessons/0/pictures/0/py", json!("qù le"), "[go] the pinyin \"qù le\" of 去 cannot be read"),
            ("book1", "/lessons/0/pictures/0/alt", json!(" "), "[go] the description or the set of the picture is empty"),
            ("book1", "/near/0/0", json!("走"), "is in the list of near words and in no lesson"),
            ("sentences", "/sentences/0/t/1", json!("明天"), "明天 has no role"),
            ("sentences", "/sentences/0/t/1", json!({"w": "明天", "r": "punct"}), "明天 in t has the role punct but is a word"),
            ("sentences", "/passages/0/lines/0/t/1", json!("去。"), "去。 in a line has punctuation in it"),
            ("sentences", "/sentences/0/keys", json!([["買"], ["賣", "sell"]]), "none of its key words 賣 sell"),
            ("sentences", "/sentences/0/orders", json!([[0, 1, 2]]), "must hold every number from 0 to 3 once"),
            ("sentences", "/sentences/0/orders", json!([[0, 0, 2, 3]]), "must hold every number from 0 to 3 once"),
            ("sentences", "/sentences/0/orders", json!([[0, 1, 2, 3]]), "same sentence as another order"),
            ("sentences", "/sentences/0/orders", json!([[1, 0, 2, 3], [1, 0, 2, 3]]), "same sentence as another order"),
            ("sentences", "/sentences/0/blank", json!([9]), "blank is 9, but there are only 5"),
            ("sentences", "/sentences/0/blank", json!([4]), "blank points to the punctuation mark"),
            ("sentences", "/sentences/0/blank", json!([]), "blank is empty"),
            ("sentences", "/sentences/0/extra", json!(["茶", "茶"]), "the extra word \"茶\" is used more than once"),
            ("sentences", "/sentences/0/level", json!(4), "the level is 4"),
            ("sentences", "/passages/0/lines", long(&at("sentences", "/passages/0/lines/0"), 2), "there are 2 lines"),
            ("sentences", "/senses/0/uses", long(&at("sentences", "/senses/0/uses/0"), 6), "there are 6 uses, and there must be 3 to 5"),
            ("sentences", "/senses/0/uses/0/sense", json!(2), "sense is 2"),
            ("stories", "/stories/0/source", json!("textbook"), "must be \"original\""),
            ("stories", "/stories/0/questions", json!([]), "there are 0 questions"),
            ("stories", "/stories/0/questions/0/answer", json!(2), "answer is 2"),
            (
                "stories",
                "/stories/0/questions/0/options/1",
                at("stories", "/stories/0/questions/0/options/0"),
                "the option \"我去\" is used more than once",
            ),
            ("stories", "/stories/0/events", long(&at("stories", "/stories/0/events/0"), 7), "there are 7 events"),
            ("stories", "/stories/0/events/0/picture", json!("cat"), "the picture \"cat\" is not in pictures.json"),
            ("stories", "/stories/0/statements/0/t/0", json!("你"), "not in vocab.json: 你"),
            ("stories", "/paragraphs/0/lines", long(&at("stories", "/paragraphs/0/lines/0"), 3), "there are 3 lines"),
            ("patterns", "/patterns/0/wrong_rules", json!(["a", "b"]), "there are 2 wrong_rules, and there must be 3"),
            ("patterns", "/patterns/0/examples", long(&at("patterns", "/patterns/0/examples/0"), 3), "there are 3 examples"),
            ("patterns", "/patterns/0/examples/0/slot", json!([0, 1]), "slot has 2 places for the 3 words"),
            ("patterns", "/patterns/0/examples/0/slot", json!([0, 1, 2]), "slot is 2"),
            ("patterns", "/patterns/0/needs", json!(["nope"]), "needs names the pattern \"nope\""),
            ("patterns", "/patterns/0/contrast", json!(["nope"]), "contrast names the pattern \"nope\""),
            ("patterns", "/patterns/0/needs", json!(["bei"]), "form a circle: ba → bei → ba"),
            ("patterns", "/patterns/0/lesson", json!({"book": 7, "lesson": 1}), "no book 7 lesson 1"),
            ("grammar", "/cues/0/pattern", json!("nope"), "[c1] pattern names the pattern \"nope\""),
            ("grammar", "/cues/0/cue", json!([4]), "cue is 4"),
            ("grammar", "/cues/0/options", json!(["a", "a"]), "the option \"a\" is used more than once"),
            ("grammar", "/particles/0/gaps", json!([4]), "gap 4 is outside a sentence of 3 words"),
            ("grammar", "/particles/0/others", json!(["了"]), "the particle \"了\" is used more than once"),
            ("grammar", "/transforms/0/accept", json!(["我不去", "我不去。"]), "\"我不去。\" has punctuation"),
            ("grammar", "/transforms/0/accept", json!(["不去"]), "the shown answer \"我不去\" is not in accept"),
            ("grammar", "/combines/0/pair", json!(["一"]), "there are 1 words in pair"),
            ("grammar", "/timeline/0/blank", json!([1]), "blank hides \"去\", but the marker is 了"),
            ("grammar", "/contrasts/0/answer", json!(5), "answer is 5"),
            ("grammar", "/mixed/0/blank", json!(8), "blank is 8"),
            ("grammar", "/mixed/0/answer", json!(1), "the answer is 買, but the sentence has 喝 there"),
            ("grammar", "/mixed/0/pattern", json!("nope"), "[m1] pattern names"),
            ("grammar", "/judge/0/fix", json!(["我去"]), "marked correct but has an error or a fix"),
            ("grammar", "/judge/1/error", json!(""), "its error has no name"),
            ("grammar", "/judge/1/fix", json!(["你去"]), "the shown answer \"我去\" is not in fix"),
            ("grammar", "/fix/0/errors/0/at", json!(4), "at is 4"),
            ("grammar", "/fix/0/errors/0/accept", json!(["茶。"]), "\"茶。\" has punctuation"),
            ("grammar", "/fix/0/errors/0/accept", json!(["書"]), "accepted as its own replacement"),
            ("grammar", "/faded/0/items", long(&at("grammar", "/faded/0/items/0"), 4), "there are 4 items"),
            ("grammar", "/faded/0/rule", json!(""), "the rule is missing"),
            ("grammar", "/faded/0/heads", json!(["x", "x", ""]), "there are 2 column heads"),
            ("grammar", "/faded/0/items/0/steps", json!([]), "has 0 steps"),
            ("grammar", "/faded/0/items/0/steps/0/wrong", json!(["你"]), "there are 1 wrong choices"),
            ("grammar", "/faded/0/items/0/steps/0/wrong", json!(["你", "我"]), "the choice \"我\" is used more than once"),
            ("grammar", "/skills/0/hints", json!(["1", "2"]), "there are 2 hints"),
            ("grammar", "/complements/targets/0/parts", json!(["喝", "得", "飽"]), "飽 in 喝得飽 is neither"),
            ("drills", "/substitution/0/slot", json!(3), "slot is 3"),
            ("drills", "/substitution/0/cues/0/picture", json!("cat"), "the picture \"cat\""),
            ("drills", "/expansion/0/steps/0/gaps", json!([3]), "gap 3 is outside a sentence of 2 words"),
            ("drills", "/expansion/0/steps/0/gaps", json!([2]), "adding 明天 at one of the gaps does not give"),
            ("drills", "/qa/0/accept", json!(["我不去", "我去"]), "\"我去\" does not contain 不"),
            ("drills", "/slots/verbs/0/places", json!(["學校"]), "the place 學校 of 喝 is not in places"),
            ("drills", "/sorts/0/cards/0/group", json!("h"), "belongs to the unknown group \"h\""),
            ("drills", "/explorers/0/views/1/set", json!([2]), "set is 2"),
            ("drills", "/explorers/0/views/1/set", json!([0]), "set [0] has more than one view"),
            ("drills", "/explorers/0/views", json!([at("drills", "/explorers/0/views/0")]), "1 of 2 combinations"),
            ("classifiers", "/nouns/0/accept", json!(["張"]), "the measure word 張 is not in classifiers"),
            ("classifiers", "/nouns/0/picture", json!("cat"), "[書] the picture \"cat\""),
            ("collocations", "/verbs/0/wrong", json!({"茶": "x"}), "茶 is listed as an object and as wrong"),
            ("scenes", "/scenes/0/start", json!("c"), "the start \"c\" is not a node"),
            ("scenes", "/scenes/0/nodes/a/choices/0/to", json!("c"), "leads to \"c\", which is not a node"),
            ("scenes", "/scenes/0/nodes/a/choices/0/to", json!("a"), "node b cannot be reached"),
            ("scenes", "/scenes/0/nodes/a/choices/0/to", json!("a"), "no ending can be reached from node a"),
            ("scenes", "/scenes/0/nodes/b/ending", json!(null), "node b has no choices and no ending"),
            ("scenes", "/scenes/0/nodes/a/ending", json!("x"), "node a has an ending and also choices"),
            ("sounds", "/minimal/0/contrast", json!("n / l"), "do not show the contrast \"n / l\""),
            ("sounds", "/minimal/1/contrast", json!("tone"), "do not show the contrast \"tone\""),
            ("sounds", "/pairs/12/spoken", json!([3, 3]), "[水果] spoken is [3, 3], but the tone rules give [2, 3]"),
            ("sounds", "/pairs/0/citation", json!([1, 2]), "citation is [1, 2], but the reading has [1, 1]"),
            ("sounds", "/pairs", json!([at("sounds", "/pairs/0")]), "no word for the tones 1+2"),
            ("components", "/chars/0/radical", json!("氵"), "\"氵\" is not one of the 214"),
            ("components", "/chars/1/parts", json!([{"c": "清", "role": "form", "note": "x"}]), "parts of each other: 清 → 青 → 清"),
            ("components", "/series/0/members/1/regular", json!(true), "regular is true for 睛"),
            ("components", "/parts/0/note", json!("馬 and 马"), "Simplified characters 马"),
            ("components", "/words/0", entry("开", "ㄎㄞ"), "开 is written with a Simplified character"),
            ("strokes", "/十/medians", json!([[[0, 0]]]), "there are 2 outlines and 1 centre lines"),
            ("writing", "/chars/0", entry("九", "ㄐㄧㄡˇ"), "九 in chars has no stroke data"),
            ("writing", "/rules/0/examples/0/strokes", json!([2]), "a stroke of 十 in a rule is 2"),
            ("writing", "/types", json!([]), "there are 0 stroke types"),
            ("radicals", "/radicals/1/c", json!("二"), "number 2 at place 2 is not this Kangxi radical"),
            ("radicals", "/radicals", json!([at("radicals", "/radicals/0")]), "there are 1 radicals"),
            ("radicals", "/chars/清", json!([215, 8]), "the radical number 215"),
            ("pictures", "/pictures/cha/svg", json!("<svg viewBox=\"0 0 1 1\"><script></script></svg>"), "svg contains <script"),
            ("pictures", "/prompts/0/picture", json!("cat"), "[h1] the picture \"cat\""),
            ("checker", "/rules/0/find", json!(["[ num cat ]"]), "cat"),
            ("checker", "/rules/0/why", json!("马"), "Simplified characters 马"),
            ("objects", "/objects/0/phrase_zy", json!("ㄧˋ ㄅㄣˇ ㄕㄨ"), "do not agree"),
            ("objects", "/objects/0/mw", json!("張"), "does not hold the word and 張"),
            ("lessons", "/citation", json!("Book {book}"), "the citation has no {lesson}"),
            ("lessons", "/skills/0/lesson/book", json!(7), "no book 7 lesson 15"),
        ];
        for (file, path, value, want) in cases {
            let mut files = good.clone();
            let place = files.get_mut(file).unwrap();
            match place.pointer_mut(path) {
                Some(v) => *v = value,

                None => {
                    let (parent, key) = path.rsplit_once('/').unwrap();
                    place.pointer_mut(parent).unwrap()[key] = value;
                }
            }
            let errors = lines(&run(&files).errors);
            let found = errors.iter().any(|e| e.starts_with(&format!("{file}.json")) && e.contains(want));
            assert!(found, "{file} {path}: no error with {want:?} in {errors:#?}");
        }
    }

    #[test]
    fn missing_and_unknown_files_are_warnings() {
        let mut files = good();
        files.remove("scenes");
        files.insert("extra".into(), json!({"note": "们"}));
        let r = run(&files);
        assert_eq!(lines(&r.errors), ["extra.json [] Simplified characters 们 in \"们\""]);
        let w = lines(&r.warnings);
        assert!(w[0].starts_with("scenes.json [] the file is missing"), "{w:?}");
        assert!(w[1].starts_with("extra.json [] this file name is not a known pack"), "{w:?}");
    }

    #[test]
    fn words_and_tags_that_are_not_listed_are_warnings() {
        let mut files = good();
        files.get_mut("sentences").unwrap()["sentences"][0]["tags"] = json!(["food"]);
        files.get_mut("classifiers").unwrap()["nouns"][0]["w"] = json!("貓");
        let r = run(&files);
        assert_eq!(lines(&r.errors), [""; 0]);
        let w = lines(&r.warnings).join("\n");
        assert!(w.contains("tags that are not pattern ids: food"), "{w}");
        assert!(w.contains("without a lexicon entry or reading: 貓"), "{w}");
    }

    #[test]
    fn a_word_may_carry_everything_itself() {
        let mut files = good();
        let t = json!({"w": "後天", "r": "time", "zy": "ㄏㄡˋ ㄊㄧㄢ", "py": "hòu tiān", "en": "x"});
        files.get_mut("sentences").unwrap()["sentences"][0]["t"][1] = t;
        assert_eq!(lines(&run(&files).errors), [""; 0]);
    }

    #[test]
    fn merging_sorts_and_names_both_files() {
        let merged = |a: Value, b: Value| {
            let parts = [("a", a), ("b", b)].map(|(k, v)| (k.to_string(), v.to_string()));
            let mut report = Report::default();
            (merge(&parts.into(), &mut report), report)
        };
        let (wo, shu, cha) = (entry("我", "ㄨㄛˇ"), entry("書", "ㄕㄨ"), entry("茶", "ㄔㄚˊ"));
        let mut counted = shu.clone();
        counted["mw"] = json!(["本"]);

        let (list, report) = merged(json!([wo, shu]), json!([cha, counted, wo]));
        assert_eq!(list.iter().map(|e| e.w.as_str()).collect::<Vec<_>>(), ["我", "書", "茶"]);
        assert_eq!(list[1].mw, ["本"]);
        assert!(report.errors.is_empty() && report.warnings.is_empty());
        let text = write_lexicon(&list).unwrap();
        assert_eq!(text.lines().count(), 5);
        assert_eq!(serde_json::from_str::<Vec<LexEntry>>(&text).unwrap(), list);

        for (field, value, want) in [("en", json!("other"), "gloss"), ("zy", json!("ㄨㄛˋ"), "reading"), ("py", json!("wò"), "reading")]
        {
            let mut other = wo.clone();
            other[field] = value;
            let (_, report) = merged(json!([wo]), json!([other]));
            let e = lines(&report.errors).join("\n");
            let names = "lexicon/a.json and lexicon/b.json give this word a different ";
            assert!(e.contains("[我]") && e.contains(&format!("{names}{want}")), "{e}");
        }
    }

    #[test]
    fn stroke_index_matches_both_places() {
        let shape = json!({"strokes": ["M0,0Z"], "medians": [[[0, 0]]]});
        let mut file = shape.clone();
        file["c"] = json!("丁");
        let mut report = Report::default();
        let mut packs = load(&[("strokes".into(), json!({"一": shape}).to_string())].into(), &mut report);
        packs.stroke_files = stroke_files(&[("4e01".into(), file.to_string())].into(), &mut report);
        packs.stroke_index = Some("\"一丁\"".into());
        check(&packs, &mut report);
        assert_eq!(lines(&report.errors), [""; 0]);
        packs.stroke_index = Some("\"一七\"".into());
        check(&packs, &mut report);
        assert!(lines(&report.errors)[0].contains("do not agree about 丁七"));
    }

    #[test]
    fn components_have_all_the_strokes() {
        let shape = json!({"strokes": ["M0,0Z", "M0,0Z", "M0,0Z"], "medians": [[[0, 0]], [[0, 0]], [[0, 0]]]});
        let mut report = Report::default();
        let mut packs = load(&[("strokes".into(), json!({"亡": shape}).to_string())].into(), &mut report);
        packs.stroke_parts = Some(json!({"亡": "亠2- 乚1"}).to_string());
        check(&packs, &mut report);
        assert_eq!(lines(&report.errors), [""; 0]);
        packs.stroke_parts = Some(json!({"亡": "亠2 乚2", "丁": "一1 亅1"}).to_string());
        check(&packs, &mut report);
        let all = lines(&report.errors).join("\n");
        assert!(all.contains("丁 has components and no strokes") && all.contains("have 4 strokes, and 亡 has 3"), "{all}");
    }

    #[test]
    fn kangxi_list() {
        assert_eq!(KANGXI.chars().count(), 214);
        assert_eq!([kangxi('一'), kangxi('水'), kangxi('青'), kangxi('龠')], [Some(1), Some(85), Some(174), Some(214)]);
        assert_eq!(kangxi('我'), None);
    }
}
