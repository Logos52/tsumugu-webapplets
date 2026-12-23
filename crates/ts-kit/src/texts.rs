use ts_core::app::Spoken;
use ts_core::prelude::*;
use ts_lang::script::{is_han, simplified_only};
use ts_packs::{SentencePack, StoryPack};
use ts_sched::known::{Tally, tally};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub t: Vec<Tok>,
    pub zh: String,
    pub en: String,
    pub audio: Vec<AudioRef>,
}

impl Spoken for Line {
    fn text(&self) -> String {
        self.zh.clone()
    }
    fn audio(&self) -> &[AudioRef] {
        &self.audio
    }
}

impl From<ts_packs::Line> for Line {
    fn from(l: ts_packs::Line) -> Line {
        Line { zh: ts_packs::text(&l.t), t: l.t, en: l.en, audio: l.audio }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Source {
    #[default]
    Original,
    Textbook,
    Own,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Text {
    pub id: String,
    pub title: String,
    pub title_zh: Vec<Tok>,
    pub level: u8,
    pub source: Source,
    pub lines: Vec<Line>,
}

pub fn is_word(t: &Tok) -> bool {
    !t.is_punct() && t.w.chars().any(is_han)
}

pub type Notes = BTreeMap<String, WordNote>;

pub fn status(notes: &Notes, w: &str) -> Status {
    notes.get(w).and_then(|n| n.status).unwrap_or_default()
}

impl Text {
    pub fn words(&self) -> impl Iterator<Item = &str> {
        self.lines.iter().flat_map(|l| &l.t).filter(|t| is_word(t)).map(|t| t.w.as_str())
    }
    pub fn tally(&self, notes: &Notes) -> Tally {
        tally(self.words(), |w| status(notes, w))
    }
    pub fn places(&self, w: &str) -> Vec<(usize, usize)> {
        let of = |(i, l): (usize, &Line)| l.t.iter().enumerate().filter(|(_, t)| t.w == w).map(|(k, _)| (i, k)).collect::<Vec<_>>();
        self.lines.iter().enumerate().flat_map(of).collect()
    }
    pub fn clips(&self, env: &Env, voice: Voice, from: usize) -> Vec<(usize, Clip)> {
        self.lines.iter().enumerate().skip(from).filter_map(|(i, l)| Some((i, env.say(voice, l)?))).collect()
    }
    pub fn facts(&self) -> String {
        let words = match self.words().count() {
            1 => "1 word".to_string(),
            n => format!("{n} words"),
        };
        if self.source == Source::Own { format!("Your own text, {words}") } else { format!("Level {}, {words}", self.level) }
    }
    pub fn name(&self) -> String {
        format!("{} {}", ts_packs::text(&self.title_zh), self.title).trim().to_string()
    }
    pub fn heading<M>(&self, vx: &Vx) -> Node<M> {
        span()
            .class("title-text")
            .kid(when(!self.title_zh.is_empty(), || zh::line(&self.title_zh).plain().view(vx).class("small")))
            .kid(zh::mixed(&self.title).class("t-en"))
    }
}

pub fn passages(env: &Env) -> Result<Vec<Text>, Fault> {
    let pack: SentencePack = env.pack("sentences")?;
    let mut all: Vec<Text> = pack
        .passages
        .into_iter()
        .filter(|p| !p.lines.is_empty())
        .map(|p| Text {
            id: p.id,
            title: p.title_en,
            level: p.level,
            lines: p.lines.into_iter().map(Line::from).collect(),
            ..Text::default()
        })
        .collect();
    if all.is_empty() {
        return Err(Fault::pack("sentences", "it has no passages"));
    }
    all.sort_by_key(|t| t.level);
    Ok(all)
}

pub fn stories(json: &str) -> Result<Vec<Text>, Fault> {
    let pack: StoryPack = serde_json::from_str(json).map_err(|e| Fault::pack("stories", e))?;
    let all: Vec<Text> = pack
        .stories
        .into_iter()
        .filter(|s| !s.lines.is_empty())
        .map(|s| Text {
            id: s.id,
            title: s.title_en,
            title_zh: s.title,
            level: s.level,
            source: if s.source.eq_ignore_ascii_case("textbook") { Source::Textbook } else { Source::Original },
            lines: s.lines.into_iter().map(Line::from).collect(),
        })
        .collect();
    let written: String = all.iter().flat_map(|s| s.lines.iter().map(|l| l.zh.clone()).chain([ts_packs::text(&s.title_zh)])).collect();
    if !simplified_only(&written).is_empty() {
        return Err(Fault::pack("stories", "it has Simplified characters"));
    }
    Ok(all)
}

pub fn ask_for_stories<M: 'static>(cx: &mut Cx<M>, wrap: impl Fn(Result<String, Fault>) -> M + 'static) -> Option<String> {
    match cx.env.config.packs.get("stories").cloned()? {
        PackRef::Inline(v) => Some(v.to_string()),
        PackRef::Url(url) => {
            cx.push(Effect::Fetch { url, body: None, on: Rc::new(move |r| Some(wrap(r))) });
            None
        }
    }
}
