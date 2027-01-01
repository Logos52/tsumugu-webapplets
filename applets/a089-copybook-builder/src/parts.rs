use ts_kit::packs::Passage;
use ts_kit::paper::reading;
use ts_kit::paste::{Own, cut, sentences};
use ts_kit::prelude::*;
use ts_kit::texts::Line;

const WORDS: usize = 60;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Source {
    Words(u8),
    Text(String),
    Own(Own),
}

#[derive(Clone, Debug)]
pub struct Piece {
    pub c: String,
    pub reading: String,
    pub glyph: Option<Rc<Glyph>>,
    pub punct: bool,
}

#[derive(Clone, Debug)]
pub struct Verse {
    pub of: Vec<Piece>,
    pub en: String,
}

#[derive(Clone, Debug)]
pub struct Section {
    pub title: String,
    pub words: bool,
    pub verses: Vec<Verse>,
}

pub fn lessons(env: &Env) -> Vec<(u8, String)> {
    let everyday = (EVERYDAY, if env.config.vocab.is_some() { "Your own words" } else { "Everyday words" }.to_string());
    let of = env.book.iter().flat_map(|b| &b.lessons).map(|l| (l.lesson, format!("Lesson {}: {}", l.lesson, l.title)));
    std::iter::once(everyday).chain(of).collect()
}

fn pieces(w: &str, syl: &[Syl], punct: bool, glyphs: &Glyphs, ruby: Ruby) -> Vec<Piece> {
    let one = |(i, c): (usize, char)| {
        let c = c.to_string();
        let said = if punct { String::new() } else { syl.get(i).map(|s| reading(s, ruby)).unwrap_or_default() };
        Piece { glyph: if punct { None } else { glyphs.get(&c) }, reading: said, punct, c }
    };
    w.chars().filter(|c| !c.is_whitespace()).enumerate().map(one).collect()
}

fn verse(env: &Env, l: &Line, glyphs: &Glyphs, ruby: Ruby) -> Verse {
    let said = zh::in_line(env, &l.t, |_| true);
    let of = l.t.iter().zip(&said).flat_map(|(t, syl)| pieces(&t.w, syl, t.is_punct(), glyphs, ruby)).collect();
    Verse { of, en: l.en.clone() }
}

impl Source {
    pub fn name(&self, env: &Env, passages: &[Passage]) -> String {
        match self {
            Source::Words(n) => lessons(env).into_iter().find(|l| l.0 == *n).map_or_else(|| "Words".into(), |l| l.1),
            Source::Text(id) => passages.iter().find(|p| p.id == *id).map(|p| p.title_en.clone()).unwrap_or_default(),
            Source::Own(o) => o.title.clone(),
        }
    }

    pub fn section(&self, env: &Env, passages: &[Passage], glyphs: &Glyphs, ruby: Ruby) -> Option<Section> {
        let title = self.name(env, passages);
        let verses: Vec<Verse> = match self {
            Source::Words(n) => {
                let words = if *n == EVERYDAY { env.everyday().to_vec() } else { env.lesson_words(*n) };
                let one = |w: &Word| Verse { of: pieces(&w.w, &w.syl, false, glyphs, ruby), en: w.en.clone() };
                words.iter().take(WORDS).map(one).collect()
            }
            Source::Text(id) => {
                let p = passages.iter().find(|p| p.id == *id)?;
                p.lines.iter().cloned().map(Line::from).map(|l| verse(env, &l, glyphs, ruby)).collect()
            }
            Source::Own(o) => sentences(&o.text).iter().map(|s| verse(env, &cut(env, s), glyphs, ruby)).collect(),
        };
        (!verses.is_empty()).then_some(Section { title, words: matches!(self, Source::Words(_)), verses })
    }
}

impl Section {
    pub fn letters(&self) -> Vec<String> {
        self.verses.iter().flat_map(|v| &v.of).filter(|p| !p.punct).map(|p| p.c.clone()).collect()
    }
    pub fn missing(&self) -> impl Iterator<Item = &str> {
        self.verses.iter().flat_map(|v| &v.of).filter(|p| !p.punct && p.glyph.is_none()).map(|p| p.c.as_str())
    }
}
