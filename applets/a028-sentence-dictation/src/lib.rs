//! Sentence dictation: a sentence is played, the learner writes it in characters or zhuyin,
//! and every character is marked. Wrong characters, wrong tones and wrong homophones are
//! counted apart.

pub mod marking;

use marking::{Count, Got, Kind, Readings};
use ts_kit::packs::{Sentence, SentencePack};
use ts_kit::prelude::*;
use ts_kit::typed::Look;

const ROUND: usize = 5;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    run: Run,
    text: String,
    keys: bool,
    plays: u32,
    /// All sentences of this round together.
    sum: Count,
    replays: u32,
}

pub struct App {
    pub run: Run,
    pub typed: Typed,
    pub speaker: Speaker,
    pub sum: Count,
    /// Times a sentence was played again in this round.
    pub replays: u32,
    /// The marks of the answer on the screen. Empty before it is checked.
    pub marks: Vec<marking::Mark>,
    pack: Vec<Sentence>,
    known: Readings,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Start,
    Play,
    Slow,
    Sound(Sound),
    Type(TypedMsg),
    Check,
    Next,
}

impl App {
    pub fn pack(&self) -> &[Sentence] {
        &self.pack
    }
    /// The sentence the round has reached.
    pub fn sentence(&self) -> &Sentence {
        let id = self.run.id();
        self.pack.iter().find(|s| s.id == id).unwrap_or(&self.pack[0])
    }
    fn say(&mut self, cx: &mut Cx<Msg>, rate: f32) {
        let clip = cx.env.clip(&self.sentence().t);
        self.speaker.play(cx, Play::one(clip).rate(rate), Msg::Sound);
    }
    fn ask(&mut self, cx: &mut Cx<Msg>) {
        self.typed.clear();
        self.marks.clear();
        self.speaker.reset();
        self.say(cx, 1.0);
        // With the keys on the screen a phone should not open its own keyboard as well.
        if !self.typed.keys {
            cx.focus("answer");
        }
    }
    fn mark(&self, env: &Env) -> Vec<marking::Mark> {
        marking::mark(&marking::wants(env, &self.sentence().t), &marking::gots(&self.typed.text), &self.known)
    }
    /// Sentences for a round: the ones that went badly last time, then new ones from easy to
    /// hard. The short ones come first.
    fn choose(&self, cx: &mut Cx<Msg>) -> Vec<String> {
        let log = cx.store.log();
        let went = |id: &str| log.iter().rev().find(|r| r.applet == Self::META.slug && r.item_id == id).and_then(|r| r.correct);
        let mut all: Vec<(u8, u8, u64, &Sentence)> = self
            .pack
            .iter()
            .map(|s| {
                let rank = match went(&s.id) {
                    Some(false) => 0,
                    None => 1,
                    Some(true) => 2,
                };
                (rank, s.level, cx.rng.next_u64(), s)
            })
            .collect();
        all.sort_by_key(|(a, b, c, _)| (*a, *b, *c));
        all.truncate(cx.env.option("rounds", ROUND));
        all.sort_by_key(|(.., s)| ts_kit::packs::bare(&s.t).chars().count());
        all.into_iter().map(|(.., s)| s.id.clone()).collect()
    }
    fn check(&mut self, cx: &mut Cx<Msg>) {
        if self.run.stage != Stage::Ask || self.typed.is_empty() {
            return;
        }
        let env = cx.env.clone();
        self.marks = self.mark(&env);
        let n = Count::new(&self.marks);
        self.sum.add(n);
        self.replays += self.speaker.replays();
        let mark = match n {
            n if n.mistakes() == 0 => Mark::Right,
            // Everything was heard right, and a character was confused with another.
            n if n.characters + n.tones == 0 => Mark::Half,
            _ => Mark::Wrong,
        };
        let ms = self.run.judge(cx, mark, "cells");
        let s = self.sentence();
        let got = marking::gots(&self.typed.text);
        let zhuyin = got.iter().filter(|g| matches!(g, Got::Syl(_))).count();
        let mode = match zhuyin {
            0 => "characters",
            z if z == got.len() => "zhuyin",
            _ => "mixed",
        };
        let error = match n {
            n if n.characters > 0 => Some(ErrorType::Syllable),
            n if n.tones > 0 => Some(ErrorType::Tone),
            n if n.homophones > 0 => Some(ErrorType::Form),
            _ => None,
        };
        let wrong: BTreeSet<usize> =
            self.marks.iter().filter(|m| m.kind != Kind::Right).filter_map(|m| m.want.as_ref()).map(|w| w.word).collect();
        let missed: Vec<&str> = wrong.into_iter().map(|i| s.t[i].w.as_str()).collect();
        let r = Scored::new(&s.id).right(n.mistakes() == 0).error(error).ms(ms).skill(Skill::Listen);
        let r = r.with("sentence", s.id.as_str()).with("mode", mode).with("replays", self.speaker.replays());
        let r = r.with("characterErrors", n.characters).with("toneErrors", n.tones).with("homophoneErrors", n.homophones);
        cx.result(r.with("missed", missed).with("typed", self.typed.text.trim()));
        cx.hush();
        self.speaker.on = false;
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 28,
        slug: "sentence-dictation",
        title: "Sentence dictation",
        how: "Listen to the sentence and write it down, in characters with your own keyboard or in zhuyin with the keys on the screen. Every character is then marked. Play the sentence as often as you like.",
        packs: &["sentences"],
        states: &["idle", "playing", "typing", "diff-shown", "done", "error"],
        note: "",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let pack: SentencePack = cx.env.pack("sentences")?;
        let pack: Vec<Sentence> = pack.sentences.into_iter().filter(|s| s.tags.iter().any(|t| t == "dictation")).collect();
        if pack.is_empty() {
            return Err(Fault::pack("sentences", "it has no sentences for dictation"));
        }
        let s: Saved = saved.and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
        let mut typed = Typed::default();
        typed.keys = s.keys;
        let mut app = App {
            run: s.run,
            typed,
            speaker: Speaker { plays: s.plays, ..Speaker::default() },
            sum: s.sum,
            replays: s.replays,
            marks: vec![],
            pack,
            known: marking::readings(&cx.env),
        };
        if !app.run.ids.iter().all(|id| app.pack.iter().any(|s| s.id == *id)) {
            app.run = Run::default();
            return Ok(app);
        }
        app.run.resume(cx.now);
        // The letters of an unfinished syllable go back through the keys, so that the next
        // key joins them.
        let open = |c: &char| ('ㄅ'..='ㄩ').contains(c);
        let end = s.text.len() - s.text.chars().rev().take_while(open).map(char::len_utf8).sum::<usize>();
        app.typed.update(TypedMsg::Text(s.text[..end].into()));
        s.text[end..].chars().for_each(|c| app.typed.update(TypedMsg::Key(c)));
        if app.run.stage == Stage::Told {
            app.marks = app.mark(&cx.env);
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Start => {
                self.run = Run::start(self.choose(cx), cx.now);
                (self.sum, self.replays) = Default::default();
                self.ask(cx);
            }
            Msg::Play => self.say(cx, 1.0),
            Msg::Slow => self.say(cx, 0.65),
            Msg::Sound(s) => {
                self.speaker.hear(&s);
            }
            Msg::Type(m) => {
                if self.run.stage == Stage::Ask {
                    if matches!(m, TypedMsg::Key(_) | TypedMsg::Back) {
                        cx.sfx(Sfx::Tap);
                    }
                    self.typed.update(m);
                }
            }
            Msg::Check => self.check(cx),
            Msg::Next => {
                let n = self.sum;
                let extra = json!({
                    "characters": n.of, "charactersRight": n.right, "characterErrors": n.characters,
                    "toneErrors": n.tones, "homophoneErrors": n.homophones, "replays": self.replays,
                });
                if self.run.next(cx, extra) {
                    self.typed.clear();
                    self.marks.clear();
                    self.speaker.reset();
                } else {
                    self.ask(cx);
                }
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => start("You hear a sentence. Write it down, in characters or in zhuyin.", Msg::Start)
                .mark(vx, "寫", "ㄒㄧㄝˇ", "write")
                .view(),
            Stage::Ask => self.writing(vx),
            Stage::Told => self.marked(vx),
            Stage::Done => self.last(vx),
        }
    }

    fn state(&self) -> &'static str {
        match self.run.stage {
            Stage::Idle => "idle",
            Stage::Ask if self.speaker.on => "playing",
            Stage::Ask => "typing",
            Stage::Told => "diff-shown",
            Stage::Done => "done",
        }
    }

    fn save(&self) -> Value {
        json!(Saved {
            run: self.run.clone(),
            text: self.typed.text.clone(),
            keys: self.typed.keys,
            plays: self.speaker.plays,
            sum: self.sum,
            replays: self.replays,
        })
    }
}

fn zh(s: impl Into<Str>) -> Node<Msg> {
    span().zh().text(s)
}

fn times(n: u32) -> String {
    match n {
        0 => "Not played again yet.".into(),
        1 => "Played again once.".into(),
        n => format!("Played again {n} times."),
    }
}

impl App {
    fn writing(&self, vx: &Vx) -> Node<Msg> {
        let n = marking::wants(vx.env, &self.sentence().t).len();
        let look = Look::new("Your sentence").hint("Characters or zhuyin").zh().keys();
        let body = div()
            .class("scene sd-ask")
            .class_if(self.typed.keys, "with-keys")
            .kid(h2("Write the sentence you hear.").class("ask"))
            .kid(
                div()
                    .class("sd-play")
                    .kid(self.speaker.button("Play the sentence", Msg::Play))
                    .kid(div().class("sd-about").kid(p(format!("{n} characters"))).kid(self.speaker.voice())),
            )
            .kid(self.typed.view(vx, look, Msg::Type));
        let dock = dock(
            times(self.speaker.replays()),
            vec![
                btn("Play slowly").class("btn").id("slow").on_click(Msg::Slow),
                btn("Check").class("go").id("check").hotkey("Enter").disabled(self.typed.is_empty()).on_click(Msg::Check),
            ],
        );
        screen::scene(self.run.strip(), body, dock)
    }

    /// One practice cell with the character of the sentence, the teacher's mark, and what the
    /// learner wrote when it was wrong.
    fn cell(&self, i: usize, m: &marking::Mark) -> Node<Msg> {
        let right = m.kind == Kind::Right;
        let said = match (&m.want, &m.got) {
            (Some(_), Some(_)) if right => "right".to_string(),
            (Some(_), Some(_)) => format!("wrong, {}", m.kind.label()),
            _ => m.kind.label().into(),
        };
        let c = m.want.as_ref().map(|w| w.c.to_string()).unwrap_or_default();
        div()
            .class("sd-col")
            .class(if right { "good" } else { "bad" })
            .class_if(m.kind == Kind::Extra, "extra")
            .style(format!("--i:{i}"))
            .role("listitem")
            .kid(
                span()
                    .class("cell")
                    .kid(span().class("h zh").attr("lang", "zh-Hant-TW").text(c))
                    .kid(icon(if right { "check" } else { "cross" }).class("sd-mark")),
            )
            .kid(span().class("sr").text(format!(" {said} ")))
            .kid(when(!right, || match &m.got {
                Some(g) => {
                    let t = g.text();
                    span()
                        .class("sd-got")
                        .kid(span().class("sr").text("You wrote "))
                        .kid(zh(t.clone()).class_if(t.chars().count() > 1, "long"))
                }
                None => span().class("sd-got none").hidden_from_readers().text("–"),
            }))
            .kid(when(!right, || span().class("sd-kind").hidden_from_readers().text(m.kind.label())))
    }

    /// One line for the first mistake of each kind.
    fn reasons(&self, vx: &Vx) -> Vec<Node<Msg>> {
        let s = self.sentence();
        let first = |k: Kind| self.marks.iter().find(|m| m.kind == k).and_then(|m| Some((m.want.as_ref()?, m.got.as_ref()?)));
        let say = |s: &Syl| if vx.ruby == Ruby::Pinyin { span().text(s.pinyin()) } else { zh(s.zhuyin()) };
        let mut out = Vec::new();
        if let Some((w, g)) = first(Kind::Tone)
            && let Some(syl) = &w.syl
        {
            let other = match g {
                Got::Char(c) => self.known.get(c).and_then(|r| r.iter().find(|s| s.base == syl.base)).cloned(),
                Got::Syl(s) => Some(s.clone()),
                Got::Other(_) => None,
            };
            let mut n = p("Tone: ").kid(zh(w.c.to_string())).text(" is ").kid(say(syl)).text(". You wrote ");
            if let Got::Char(c) = g {
                n = n.kid(zh(c.to_string())).text(", ");
            }
            out.push(n.kids(other.iter().map(say)).text("."));
        }
        if let Some((w, g)) = first(Kind::Homophone) {
            let t = &s.t[w.word];
            out.push(
                p("Homophone: ")
                    .kid(zh(g.text()))
                    .text(" sounds the same. Here the word is ")
                    .kid(zh(t.w.clone()))
                    .text(format!(", {}.", vx.env.gloss(t))),
            );
        }
        // Zhuyin with the tone of the sentence counts as right, and the dictionary tone is named.
        let heard = self.marks.iter().find_map(|m| match (&m.want, &m.got, m.kind) {
            (Some(w), Some(Got::Syl(g)), Kind::Right) => w.syl.as_ref().filter(|s| s.tone != g.tone && s.base == g.base).map(|s| (w, g, s)),
            _ => None,
        });
        if let Some((w, g, s)) = heard {
            let n = p("").kid(zh(w.c.to_string())).text(" is spoken ").kid(say(g)).text(" here. The dictionary has ").kid(say(s));
            out.push(n.text("."));
        }
        out
    }

    fn marked(&self, vx: &Vx) -> Node<Msg> {
        let s = self.sentence();
        let n = Count::new(&self.marks);
        let fact = |k: &'static str, v: u32| div().class_if(v > 0, "some").kid(el("dt").text(k)).kid(el("dd").text(v.to_string()));
        let body = div()
            .class("scene")
            .kid(
                div()
                    .class("sd-cells")
                    .style(format!("--n:{}", self.marks.len().max(1)))
                    .id("cells")
                    .role("list")
                    .aria("Your sentence, character by character")
                    .kids(self.marks.iter().enumerate().map(|(i, m)| self.cell(i, m))),
            )
            .kid(
                el("dl")
                    .class("facts sd-count")
                    .kid(fact("wrong characters", n.characters))
                    .kid(fact("wrong tones", n.tones))
                    .kid(fact("wrong homophones", n.homophones)),
            )
            .kid(div().class("sd-why").kids(self.reasons(vx)));
        let all = n.mistakes() == 0;
        let head = if all { "Right".to_string() } else { format!("{} of {} characters right", n.right, n.of) };
        let v = verdict(all, head)
            .kid(zh::line(&s.t).view(vx))
            .kid(p(s.en.clone()))
            .button(btn("Play the sentence").class("btn").id("again").hotkey(" ").on_click(Msg::Play))
            .next(if self.run.is_last() { "See the result" } else { "Next" }, Msg::Next);
        screen::scene(self.run.strip(), body, v.view())
    }

    fn last(&self, vx: &Vx) -> Node<Msg> {
        let n = self.sum;
        let missed = self.run.missed().into_iter().filter_map(|id| self.pack.iter().find(|s| s.id == id));
        let rows = missed.map(|s| div().class("sd-row").kid(zh::line(&s.t).view(vx).class("small")).kid(p(s.en.clone()))).collect();
        end(&self.run, Msg::Start)
            .share(n.right as f32 / n.of.max(1) as f32)
            .score(format!("{} of {} characters right", n.right, n.of))
            .fact("wrong characters", n.characters.to_string())
            .fact("wrong tones", n.tones.to_string())
            .fact("wrong homophones", n.homophones.to_string())
            .fact("replays", self.replays.to_string())
            .review("Sentences with mistakes", rows)
            .view()
    }
}

ts_kit::applet!(App);
