//! Successive relearning: type how a word sounds. A missed word goes back into the pile until
//! it has been right once or three times, and is then reviewed on a later day.

use ts_kit::lang::compare::{SylDiff, Verdict, compare, verdict as sum_up};
use ts_kit::lang::script::is_han;
use ts_kit::lang::syllable::{Script, parse_any, parse_pinyin_like};
use ts_kit::packs::strip;
use ts_kit::prelude::*;
use ts_kit::sched::session::{Outcome, Relearn};
use ts_kit::typed::Look;

/// Words in a session, when each has to be right once and when each has to be right three times.
const WORDS: [usize; 2] = [8, 5];

/// The answer that has just been checked.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    pub typed: String,
    pub outcome: Outcome,
    /// Right, with the tones as they change in speech.
    pub spoken: bool,
}

#[derive(Serialize, Deserialize)]
struct Saved {
    target: u32,
    words: Vec<String>,
    pile: Relearn<String>,
    run: Run,
    told: Option<Answer>,
    typed: String,
    left: Vec<String>,
}

pub struct App {
    /// Right answers that each word needs: 1 or 3.
    pub target: u32,
    /// The words of the session, in a fixed order.
    pub words: Vec<String>,
    pub pile: Relearn<String>,
    /// One entry for every answer, so a missed word is in it more than once.
    pub run: Run,
    pub told: Option<Answer>,
    pub typed: Typed,
    /// Words that were not finished. They come first in the next session.
    pub left: Vec<String>,
    /// Why the typed text could not be checked.
    note: &'static str,
    speaker: Speaker,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Target(u32),
    Start,
    Typed(TypedMsg),
    Check,
    Next,
    Play,
    Sound(Sound),
    Stop,
}

/// Reads what was typed, or says why it cannot be checked. That is not counted as a mistake.
pub fn read(typed: &str, want: &[Syl]) -> Result<(Script, Vec<Syl>), &'static str> {
    const SPELLING: &str = "This is not a sound in zhuyin or pinyin. Check the spelling.";
    let t = strip(typed);
    if t.is_empty() {
        return Err("Type how the word sounds first.");
    }
    if t.chars().any(is_han) {
        return Err("Type the sound, not the characters.");
    }
    match parse_any(typed.trim()) {
        Some((Script::Zhuyin, s)) => Ok((Script::Zhuyin, s)),
        _ => {
            let s = parse_pinyin_like(typed.trim(), want).ok_or(SPELLING)?;
            let bare = s.iter().all(|x| x.tone == 5) && !t.contains(|c: char| c.is_ascii_digit());
            if bare && want.iter().any(|x| x.tone != 5) {
                return Err("Add the tones, for example ma3 or mǎ.");
            }
            Ok((Script::Pinyin, s))
        }
    }
}

/// The reading with the tones as they are spoken, for example the first third tone of two.
fn spoken(w: &Word) -> Vec<Syl> {
    let tones = ts_kit::lang::sandhi::apply(&[(w.w.clone(), w.syl.clone())]);
    w.syl.iter().zip(&tones).filter_map(|(s, t)| Syl::new(&s.base, t.spoken)).collect()
}

/// Reviews without the steps of a few minutes: the repeats in the session take their place.
fn by_days() -> review::Scheduler {
    review::Scheduler { learning_steps_min: vec![], relearning_steps_min: vec![], ..Default::default() }
}

impl App {
    /// The word on top of the pile.
    pub fn top(&self) -> &str {
        self.run.id()
    }
    /// The words in the pile, the one on top first.
    pub fn queue(&self) -> Vec<String> {
        let mut p = self.pile.clone();
        let mut out: Vec<String> = Vec::new();
        while let Some(w) = p.peek().filter(|w| !out.contains(w)).cloned() {
            out.push(w);
            // A word that is right leaves the front and does not change the order of the others.
            p.answer(true);
        }
        out
    }
    /// How often a word was right and how often it was wrong.
    pub fn counts(&self, w: &str) -> (u32, u32) {
        let mine = self.run.ids.iter().zip(&self.run.marks).filter(|(id, _)| *id == w);
        mine.fold((0, 0), |(r, m), (_, mark)| if *mark == Mark::Right { (r + 1, m) } else { (r, m + 1) })
    }
    fn size(&self, env: &Env) -> usize {
        if self.target == 1 { env.option("words", WORDS[0]) } else { WORDS[1] }.max(1)
    }

    /// Words for a session: the ones that were not finished, then the ones whose sound is due,
    /// then new ones from easy to hard, then the ones that are due soonest.
    fn choose(&self, cx: &mut Cx<Msg>) -> Vec<String> {
        let env = cx.env.clone();
        let mut all: Vec<&Word> = env.words.iter().collect();
        cx.rng.shuffle(&mut all);
        let card = |w: &Word| review::card(&cx.store, &w.w, Recall::Sound);
        let rank = |w: &Word| match card(w) {
            Some(c) if c.due <= cx.now => (0, c.due),
            None => (1, f64::from(w.level)),
            Some(c) => (2, c.due),
        };
        let mut ranked: Vec<(i32, f64, &Word)> = all.into_iter().map(|w| (rank(w).0, rank(w).1, w)).collect();
        ranked.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let mut out: Vec<String> = self.left.iter().filter(|w| env.word(w).is_some()).cloned().collect();
        for (_, _, w) in ranked {
            if !out.contains(&w.w) {
                out.push(w.w.clone());
            }
        }
        out.truncate(self.size(&env));
        out
    }

    fn say(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        if let Some(w) = env.word(self.top()) {
            self.speaker.play(cx, Play::one(env.clip_word(w)), Msg::Sound);
        }
    }

    fn check(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        let Some(w) = env.word(self.top()) else { return };
        if self.run.stage != Stage::Ask {
            return;
        }
        let got = match read(&self.typed.text, &w.syl) {
            Ok((_, s)) => s,
            Err(why) => {
                self.note = why;
                cx.fx(Fx::Shake { at: "answer".into() });
                cx.focus("answer");
                return;
            }
        };
        self.note = "";
        let said = sum_up(&compare(&w.syl, &got));
        let as_spoken = said != Verdict::Correct && sum_up(&compare(&spoken(w), &got)) == Verdict::Correct;
        let right = said == Verdict::Correct || as_spoken;
        let ms = self.run.judge(cx, if right { Mark::Right } else { Mark::Wrong }, "pile");
        let outcome = self.pile.clone().answer(right).unwrap_or(Outcome::Met);
        let mut r = Scored::new(&w.id).right(right).ms(ms).word(&w.w).skill(Skill::Recall);
        r = r.with("mode", if self.target == 1 { "once" } else { "three-times" });
        if !right {
            r = r.error(if said == Verdict::ToneOnly { ErrorType::Tone } else { ErrorType::Syllable });
            r = r.with("chosen", self.typed.text.trim()).with("expected", w.py.as_str());
        }
        if outcome == Outcome::Met {
            // The first answer tells the schedule whether the word was still known.
            let knew = self.counts(&w.w).1 == 0;
            let card = review::rate_by(cx, &w.w, Recall::Sound, if knew { Rating::Good } else { Rating::Again }, &by_days());
            r = r.with("due", card.due);
            self.left.retain(|x| *x != w.w);
        }
        cx.result(r);
        self.told = Some(Answer { typed: self.typed.text.trim().to_string(), outcome, spoken: as_spoken });
        self.say(cx);
        cx.focus("next");
    }

    /// Puts the answered word where it belongs, and shows the next one.
    fn go_on(&mut self, cx: &mut Cx<Msg>) {
        if let Some(a) = self.told.take() {
            self.pile.answer(a.outcome != Outcome::Missed);
        }
        self.typed.clear();
        self.speaker.reset();
        match self.pile.peek().cloned() {
            Some(w) => {
                self.run.ids.push(w);
                self.run.next(cx, json!({}));
                cx.focus("answer");
            }
            None => self.finish(cx, false),
        }
    }

    fn finish(&mut self, cx: &mut Cx<Msg>, stopped: bool) {
        let open: Vec<String> = self.pile.finish_early().into_iter().cloned().collect();
        self.left.retain(|w| !open.contains(w));
        self.left.splice(0..0, open.iter().cloned());
        let ids: Vec<&str> = open.iter().filter_map(|w| cx.env.word(w)).map(|w| w.id.as_str()).collect();
        let sum = json!({
            "words": self.words.len(),
            "finished": self.words.len() - open.len(),
            "target": self.target,
            "stopped": stopped,
            "unfinished": ids,
        });
        self.run.next(cx, sum);
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 3,
        slug: "successive-relearning",
        title: "Successive relearning",
        how: "Type how the word sounds, in zhuyin or in pinyin with tones. A missed word goes back into the pile and comes again. A finished word leaves the pile, and you see it again on a later day.",
        packs: &[],
        states: &["idle", "prompt", "answered", "requeued", "criterion-met", "done", "error"],
        note: "",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        if cx.env.words.is_empty() {
            return Err(Fault::pack("vocab", "it has no words with a reading"));
        }
        let mut app = App {
            target: if cx.env.option("target", 1) >= 2 { 3 } else { 1 },
            words: vec![],
            pile: Relearn::new(vec![], 1),
            run: Run::default(),
            told: None,
            typed: Typed::default(),
            left: vec![],
            note: "",
            speaker: Speaker::default(),
        };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok()) {
            (app.target, app.left) = (s.target, s.left);
            if s.words.iter().chain(&s.run.ids).all(|w| cx.env.word(w).is_some()) {
                (app.words, app.pile, app.run, app.told) = (s.words, s.pile, s.run, s.told);
                app.typed.update(TypedMsg::Text(s.typed));
                app.run.resume(cx.now);
            }
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Target(n) => self.target = n,
            Msg::Start => {
                self.words = self.choose(cx);
                self.pile = Relearn::new(self.words.clone(), self.target);
                self.run = Run::start(self.words[..1].to_vec(), cx.now);
                self.told = None;
                self.typed.clear();
                self.note = "";
                cx.focus("answer");
            }
            Msg::Typed(m) => {
                if self.run.stage == Stage::Ask {
                    self.typed.update(m);
                    self.note = "";
                }
            }
            Msg::Check => self.check(cx),
            Msg::Next => {
                if self.run.stage == Stage::Told {
                    self.go_on(cx);
                }
            }
            Msg::Play => self.say(cx),
            Msg::Sound(s) => {
                self.speaker.hear(&s);
            }
            Msg::Stop => {
                if self.run.stage == Stage::Ask {
                    self.run.ids.pop();
                    self.typed.clear();
                    self.note = "";
                    self.finish(cx, true);
                }
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => self.first(vx),
            Stage::Done => self.last(vx),
            _ => self.round(vx),
        }
    }

    fn state(&self) -> &'static str {
        match (self.run.stage, self.told.as_ref().map(|a| a.outcome)) {
            (Stage::Idle, _) => "idle",
            (Stage::Done, _) => "done",
            (_, None) => "prompt",
            (_, Some(Outcome::Met)) => "criterion-met",
            (_, Some(Outcome::Again)) => "answered",
            (_, Some(Outcome::Missed)) => "requeued",
        }
    }

    fn save(&self) -> Value {
        json!(Saved {
            target: self.target,
            words: self.words.clone(),
            pile: self.pile.clone(),
            run: self.run.clone(),
            told: self.told.clone(),
            typed: self.typed.text.clone(),
            left: self.left.clone(),
        })
    }
}

fn words(n: usize) -> String {
    format!("{n} {}", if n == 1 { "word" } else { "words" })
}

impl App {
    fn target_choice(&self) -> Node<Msg> {
        choice(
            "How often each word has to be right",
            vec![("Once".into(), self.target == 1, Msg::Target(1)), ("Three times".into(), self.target == 3, Msg::Target(3))],
        )
    }

    fn first(&self, vx: &Vx) -> Node<Msg> {
        let n = self.size(vx.env).min(vx.env.words.len());
        let left = self.left.len().min(n);
        let pile = match left {
            0 => format!("The pile has {}.", words(n)),
            k => format!("The pile has {}. You did not finish {k} of them last time, so they come first.", words(n)),
        };
        start("You see a word and type how it sounds. A missed word goes back into the pile until you know it.", Msg::Start)
            .mark(vx, "再", "ㄗㄞˋ", "again")
            .kid(self.target_choice())
            .kid(p(pile))
            .view()
    }

    /// One cell for each word. It fills with the right answers and gets the teacher's tick when
    /// the word is finished.
    fn strip(&self) -> Node<Msg> {
        let met = self.words.iter().filter(|w| self.counts(w).0 >= self.target).count();
        let said = format!("{met} of {} finished", words(self.words.len()));
        let cell = |w: &String| {
            let right = self.counts(w).0;
            let part = right * 100 / self.target;
            let n = el("i").class_if(w == self.top(), "at");
            if right >= self.target { n.class("right") } else { n.style(format!("--part:{part}%")).class_if(right > 0, "part") }
        };
        div()
            .class("strip")
            .kid(span().class("count").text(format!("{met} of {} finished", self.words.len())))
            .kid(span().class("marks").role("img").aria(said).kids(self.words.iter().map(cell)))
            .kid(span().class("streak").text(if self.run.streak >= 2 { format!("{} in a row", self.run.streak) } else { String::new() }))
    }

    /// The pile. Every word of the session is one sheet of paper that stays the same element,
    /// so the styles can move it: back under other sheets, or away when it is finished.
    fn pile_view(&self, vx: &Vx) -> Node<Msg> {
        let queue = self.queue();
        let last = if self.told.is_none() { self.run.marks.len().checked_sub(1).map(|i| self.run.ids[i].as_str()) } else { None };
        let sheets = self.words.iter().map(|w| {
            let at = queue.iter().position(|x| x == w);
            let top = at == Some(0);
            let sheet = div().class("sheet").key(format!("sheet-{w}")).style(format!("--at:{}", at.unwrap_or(0).min(5)));
            let sheet = sheet.class_if(top, "top").class_if(at.is_none(), "out").class_if(last == Some(w) && at.is_some() && !top, "tuck");
            // A sheet on its way shows its word until it is gone. The others are blank.
            match vx.env.word(w) {
                Some(x) if top => sheet.kid(self.face(vx, x)),
                Some(x) if last == Some(w) => sheet.hidden_from_readers().kid(self.cells(vx, x, Ruby::None)),
                _ => sheet.hidden_from_readers(),
            }
        });
        div().class("pile").id("pile").kids(sheets)
    }

    fn cells(&self, vx: &Vx, w: &Word, ruby: Ruby) -> Node<Msg> {
        let n = w.w.chars().count().max(1) as f32;
        let cell = ((vx.width - 64.0).min(390.0) / (n * 1.47)).clamp(34.0, if self.typed.keys { 58.0 } else { 84.0 });
        zh::cells(&w.w, &w.syl, ruby).style(format!("--cell:{cell:.0}px"))
    }

    fn face(&self, vx: &Vx, w: &Word) -> Node<Msg> {
        let told = self.told.is_some();
        let say = || self.speaker.small("Play the word", Msg::Play).id("say").hotkey("p");
        let right = self.counts(&w.w).0.min(self.target);
        div()
            .class("word")
            .kid(self.cells(vx, w, if told { vx.ruby.always() } else { Ruby::None }))
            .kid(div().class("row mid").kid(p(w.en.clone()).class("gloss")).kid(when(told, say)))
            .kid(when(self.target > 1, || p(format!("Right so far: {right} of {}", self.target)).class("note")))
    }

    fn round(&self, vx: &Vx) -> Node<Msg> {
        let Some(w) = vx.env.word(self.top()) else { return empty() };
        let right = self.told.as_ref().map(|a| a.outcome != Outcome::Missed);
        let look = Look::new("Zhuyin, or pinyin with tones").hint("ㄇㄚˇ or ma3").keys().off(right.is_some()).mark(right);
        let body = div()
            .class("scene top")
            .class_if(self.typed.keys, "keys-open")
            .kid(h2("How does this word sound?").class("ask"))
            .kid(self.pile_view(vx))
            .kid(self.typed.view(vx, look, Msg::Typed));
        screen::scene(
            self.strip(),
            body,
            match &self.told {
                Some(a) => self.verdict(vx, w, a),
                None => {
                    let stop = btn("Stop here").class("btn").id("stop").on_click(Msg::Stop);
                    let check = btn("Check").class("go").id("check").hotkey("Enter").on_click(Msg::Check);
                    dock(self.note, vec![stop, check]).class("pair-dock")
                }
            },
        )
    }

    fn verdict(&self, vx: &Vx, w: &Word, a: &Answer) -> Node<Msg> {
        let in_zhuyin = matches!(read(&a.typed, &w.syl), Ok((Script::Zhuyin, _)));
        let reading = if in_zhuyin { &w.zy } else { &w.py };
        let v = match a.outcome {
            Outcome::Met => {
                let when = review::card(vx.store, &w.w, Recall::Sound).map(|c| review::wait(&c, vx.now)).unwrap_or_default();
                verdict(true, "Right").text(format!("This word is finished. You see it again in {when}."))
            }
            Outcome::Again => {
                let (right, _) = self.counts(&w.w);
                let more = match self.target - right {
                    1 => "one more right answer".to_string(),
                    n => format!("{n} more right answers"),
                };
                verdict(true, "Right").text(format!("It needs {more}, so it goes under the pile."))
            }
            Outcome::Missed => {
                let got = read(&a.typed, &w.syl).map(|x| x.1).unwrap_or_default();
                let d = compare(&w.syl, &got);
                let tones = d.iter().filter(|x| matches!(x, SylDiff::Tone { .. })).count();
                let head = match (sum_up(&d), tones) {
                    (Verdict::ToneOnly, 1) if w.syl.len() == 1 => "The syllable is right, the tone is not",
                    (Verdict::ToneOnly, 1) => "The syllables are right, one tone is not",
                    (Verdict::ToneOnly, _) => "The syllables are right, the tones are not",
                    _ => "Not this sound",
                };
                let back = match self.queue().len() - 1 {
                    0 => "It is the last word, so it comes again now.",
                    1 => "It goes back into the pile and comes after 1 other word.",
                    _ => "It goes back into the pile and comes after 2 other words.",
                };
                let line = |label: &'static str, n: Node<Msg>| div().class("row typed-row").kid(span().class("muted").text(label)).kid(n);
                verdict(false, head)
                    .kid(line("You typed", diff::syllables(&d, in_zhuyin)))
                    .kid(line("Right", span().class("diff").kid(span().class("good").text(reading.clone()))))
                    .text(back)
            }
        };
        let v = if a.spoken { v.text(format!("You typed the tones as they are spoken. Word lists write {reading}.")) } else { v };
        let done = a.outcome == Outcome::Met && self.queue().len() == 1;
        v.next(if done { "See the result" } else { "Next" }, Msg::Next).view()
    }

    fn last(&self, vx: &Vx) -> Node<Msg> {
        let open: Vec<&String> = self.pile.unmet();
        let done = self.words.len() - open.len();
        let date = |w: &str| review::card(vx.store, w, Recall::Sound);
        let first = self.words.iter().filter(|w| !open.contains(w)).filter_map(|w| date(w)).min_by(|a, b| a.due.total_cmp(&b.due));
        let row = |w: &String| vx.env.word(w).map(|x| screen::word_row(vx, &x.w, &x.en));
        let missed = self.words.iter().filter(|w| !open.contains(w) && self.counts(w).1 > 0);
        let share = self.run.share() * done as f32 / self.words.len().max(1) as f32;
        end(&self.run, Msg::Start)
            .share(share)
            .score(format!("{done} of {} finished", words(self.words.len())))
            .fact("misses", self.run.count(Mark::Wrong).to_string())
            .kid(match first {
                Some(c) => p(format!("The first of them comes back in {}.", review::wait(&c, vx.now))).class("big"),
                None => empty(),
            })
            .review("These come first next time", open.iter().filter_map(|w| row(w)).collect())
            .review("Missed at least once, then finished", missed.filter_map(row).collect())
            .kid(self.target_choice().class("wide-set"))
            .view()
    }
}

ts_kit::applet!(App);
