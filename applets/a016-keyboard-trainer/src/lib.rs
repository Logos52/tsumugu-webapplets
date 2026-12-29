pub mod typing;

use ts_kit::lang::keyboard::{Key, ROWS, SPACE};
use ts_kit::prelude::*;
use typing::{Alike, LETTERS, Layout, Press, a_minute, all_keys, can_be_typed, keys, to_practice};

pub const ROUND: usize = 10;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    chosen: Option<Layout>,
    layout: Layout,
    run: Run,
    voice: usize,
    typed: usize,
    slip: bool,
    miss: bool,
    presses: Vec<Press>,
    known: BTreeSet<char>,
}

#[derive(Default)]
pub struct App {
    pub chosen: Option<Layout>,
    pub layout: Layout,
    pub run: Run,
    pub next: Vec<String>,
    voice: usize,
    next_voice: usize,
    pub typed: usize,
    slip: bool,
    miss: bool,
    pub presses: Vec<Press>,
    pub known: BTreeSet<char>,
    last: f64,
    alike: Alike,
    speaker: Speaker,
}

#[derive(Clone, Debug)]
pub enum Msg {
    From(u8),
    Layout(Layout),
    Start,
    OnlyMissed,
    Key(char),
    Pick(usize),
    Play,
    Sound(Sound),
}

fn find<'a>(env: &'a Env, id: &str) -> Option<&'a Word> {
    env.words.iter().find(|w| w.id == id)
}

impl App {
    pub fn word<'a>(&self, env: &'a Env) -> Option<&'a Word> {
        find(env, self.run.id())
    }
    pub fn wanted(&self, env: &Env) -> Option<char> {
        all_keys(self.layout, self.word(env)?).get(self.typed).copied()
    }
    pub fn choices(&self, env: &Env) -> Vec<String> {
        let to_pick = self.layout == Layout::Pinyin && self.wanted(env).is_none();
        self.word(env).filter(|_| to_pick).map(|w| self.alike.of(w)).unwrap_or_default()
    }
    fn hint(&self, env: &Env) -> Option<char> {
        let new = |c: &char| (self.layout == Layout::Zhuyin || *c == 'v') && !self.known.contains(c);
        self.wanted(env).filter(|c| self.miss || new(c))
    }
    fn board(&self, ruby: Ruby) -> Layout {
        self.chosen.unwrap_or(if ruby == Ruby::Zhuyin { Layout::Zhuyin } else { Layout::Pinyin })
    }
    fn clip(&self, env: &Env) -> Option<Clip> {
        env.say(Voice::turn(self.voice + self.run.at()), self.word(env)?)
    }
    fn load(cx: &mut Cx<Msg>, ids: &[String], voice: usize) {
        let env = cx.env.clone();
        cx.preload(ids.iter().enumerate().filter_map(|(i, id)| env.say(Voice::turn(voice + i), find(&env, id)?)));
    }
    fn missed(&self) -> Vec<String> {
        self.run.missed().into_iter().map(String::from).collect()
    }
    fn prepare(&mut self, cx: &mut Cx<Msg>) {
        let mut words = pick::words(cx, ROUND, can_be_typed);
        words.sort_by_cached_key(|w| w.syl.len());
        self.next = words.into_iter().map(|w| w.id).collect();
        self.next_voice = cx.rng.below(Voice::COUNT);
        App::load(cx, &self.next, self.next_voice);
        App::load(cx, &self.missed(), self.voice);
    }
    fn begin(&mut self, ids: Vec<String>, voice: usize, cx: &mut Cx<Msg>) {
        self.run = Run::start(ids, cx.now);
        self.layout = self.board(cx.ruby);
        self.voice = voice;
        self.presses.clear();
        self.ask(cx);
    }
    fn ask(&mut self, cx: &mut Cx<Msg>) {
        (self.typed, self.slip, self.miss, self.last) = (0, false, false, 0.0);
        self.speaker.reset();
        self.say(cx, false);
        cx.focus("typing");
    }
    fn say(&mut self, cx: &mut Cx<Msg>, after: bool) {
        if let Some(clip) = self.clip(&cx.env) {
            let play = Play::one(clip);
            self.speaker.play(cx, if after { play.after_the_answer() } else { play }, Msg::Sound);
        }
    }
    fn wrong(&mut self, cx: &mut Cx<Msg>) {
        (self.slip, self.miss) = (true, true);
        ts_kit::feel::wrong(cx, "typing");
    }
    fn press(&mut self, c: char, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        let Some(want) = self.wanted(&env) else { return };
        if c != want {
            return self.wrong(cx);
        }
        let ms = if self.last > 0.0 { (cx.now - self.last).clamp(1.0, 10_000.0) as u32 } else { 0 };
        self.presses.push(Press { key: want, ms, missed: self.miss });
        if self.miss {
            self.known.remove(&want);
        } else {
            self.known.insert(want);
        }
        self.typed += 1;
        self.miss = false;
        self.last = cx.now;
        if self.layout == Layout::Zhuyin && self.wanted(&env).is_none() {
            self.finish(cx);
        } else {
            cx.sfx(Sfx::Tap);
        }
    }
    fn finish(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        let Some(w) = self.word(&env) else { return };
        let ms = self.run.record(if self.slip { Mark::Wrong } else { Mark::Right }, cx.now);
        let mode = json!(self.layout);
        cx.result(Scored::new(&w.id).word(&w.w).skill(Skill::Type).right(!self.slip).ms(ms).with("mode", mode));
        cx.sfx(if self.slip { Sfx::Pick } else { Sfx::Right });
        self.speaker.stop(cx);
        let sum = json!({ "mode": self.layout, "keysAMinute": a_minute(&self.presses) });
        if self.run.next(cx, sum) {
            self.typed = 0;
            self.prepare(cx);
        } else {
            self.ask(cx);
        }
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 16,
        slug: "keyboard-trainer",
        title: "Learn the keyboard",
        how: "You see a word and type it, key by key. With pinyin you type the letters without tones and then pick the word, as on a real keyboard: ü is typed v. With Zhuyin you type the symbols and then the tone, and the space bar is the first tone. A new key is marked the first time, and so is a key you miss.",
        packs: &["book1"],
        states: &["idle", "typing", "done", "error"],
        keys: &[],
        note: "You can use your own keyboard or the one on the screen.",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        if !cx.env.words.iter().any(can_be_typed) {
            return Err(Fault::pack("vocab", "it has no word that can be typed"));
        }
        let mut app = App { chosen: cx.env.option("layout", None), alike: Alike::new(&cx.env), ..App::default() };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok()) {
            (app.chosen, app.layout, app.known) = (s.chosen, s.layout, s.known);
            if !s.run.ids.is_empty() && s.run.ids.iter().all(|id| find(&cx.env, id).is_some_and(can_be_typed)) {
                (app.run, app.voice, app.slip, app.miss, app.presses) = (s.run, s.voice, s.slip, s.miss, s.presses);
                let most = app.word(&cx.env).map_or(0, |w| all_keys(app.layout, w).len());
                app.typed = s.typed.min(if app.layout == Layout::Pinyin { most } else { most.saturating_sub(1) });
                app.run.resume(cx.now);
            }
        }
        match app.run.stage {
            Stage::Idle | Stage::Done => app.prepare(cx),
            Stage::Ask | Stage::Told => App::load(cx, &app.run.ids, app.voice),
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::From(n) => cx.words_from(n),
            Msg::Layout(l) => self.chosen = Some(l),
            Msg::Start => {
                let ids = std::mem::take(&mut self.next);
                self.begin(ids, self.next_voice, cx);
            }
            Msg::OnlyMissed => {
                let ids = self.missed();
                self.begin(ids, self.voice, cx);
            }
            Msg::Key(c) if self.run.stage == Stage::Ask => self.press(c, cx),
            Msg::Pick(i) if self.run.stage == Stage::Ask => {
                let env = cx.env.clone();
                let right = self.word(&env).is_some_and(|w| self.choices(&env).get(i) == Some(&w.w));
                if right { self.finish(cx) } else { self.wrong(cx) }
            }
            Msg::Key(_) | Msg::Pick(_) => {}
            Msg::Play => self.say(cx, false),
            Msg::Sound(s) => {
                self.speaker.hear(&s);
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => start("You see a word. Find its keys, one after the other.", Msg::Start)
                .sign("keyboard")
                .kid(book::chooser(vx.env, Msg::From))
                .kid(self.what(vx.ruby))
                .view(),
            Stage::Done => {
                let clean = self.run.count(Mark::Right);
                let score = match (clean, self.run.ids.len()) {
                    (c, n) if c == n => format!("{n} words, and every key right"),
                    (c, n) => format!("{c} of {n} words without a wrong key"),
                };
                let speed = a_minute(&self.presses).map(|n| p(format!("{n} keys a minute")).class("speed"));
                end(&self.run, Msg::Start)
                    .score(score)
                    .kid(speed.unwrap_or_else(empty))
                    .kid(self.again())
                    .kid(book::chooser(vx.env, Msg::From))
                    .kid(self.what(vx.ruby))
                    .only_missed(Msg::OnlyMissed)
                    .view()
            }
            _ => match self.word(vx.env) {
                Some(w) => self.question(vx, w),
                None => empty(),
            },
        }
    }

    fn state(&self) -> &'static str {
        match self.run.stage {
            Stage::Idle => "idle",
            Stage::Done => "done",
            _ => "typing",
        }
    }

    fn save(&self) -> Value {
        json!(Saved {
            chosen: self.chosen,
            layout: self.layout,
            run: self.run.clone(),
            voice: self.voice,
            typed: self.typed,
            slip: self.slip,
            miss: self.miss,
            presses: self.presses.clone(),
            known: self.known.clone(),
        })
    }
}

impl App {
    fn what(&self, ruby: Ruby) -> Node<Msg> {
        let now = self.board(ruby);
        let of = |label: &'static str, l: Layout| (label.into(), now == l, Msg::Layout(l));
        choice("Keys to learn", vec![of("Pinyin", Layout::Pinyin), of("Zhuyin", Layout::Zhuyin)])
    }

    fn again(&self) -> Node<Msg> {
        let list = to_practice(&self.presses);
        when(!list.is_empty(), || {
            div().class("again").kid(h3("Keys to practice")).kid(div().class("caps").kids(list.into_iter().map(|c| {
                let cap = ROWS.iter().flat_map(|r| r.iter()).find(|k| k.zhuyin == c).map(|k| k.latin);
                span().class("key").kid(face(c, cap))
            })))
        })
    }

    fn question(&self, vx: &Vx, w: &Word) -> Node<Msg> {
        let ruby = if self.layout == Layout::Pinyin { Ruby::Pinyin } else { Ruby::Zhuyin };
        let word = div()
            .class("word")
            .class_if(self.clip(vx.env).is_some(), "heard")
            .kid(zh::cells(&w.w, &w.syl, ruby))
            .kid(self.speaker.small("Play the word", self.clip(vx.env).map(|_| Msg::Play)).id("play"))
            .kid(p(w.en.clone()).class("en"));
        let hint = self.hint(vx.env);
        let body = div()
            .class("scene")
            .style(format!("--n:{}", w.w.chars().count()))
            .kid(word)
            .kid(self.line(w))
            .kid(p(self.note(vx.env, hint)).class("note").attr("aria-live", "polite"))
            .kid(when(self.layout == Layout::Pinyin, || self.bar(vx, w)))
            .kid(board(self.layout, hint))
            .kid(self.speaker.problem());
        screen::scene(self.run.strip(), body, empty())
    }

    fn line(&self, w: &Word) -> Node<Msg> {
        let mut at = 0;
        let mut said = vec![];
        let groups: Vec<_> = w
            .syl
            .iter()
            .map(|s| {
                span().class("syl").kids(keys(self.layout, s).into_iter().map(|c| {
                    let class = match at.cmp(&self.typed) {
                        std::cmp::Ordering::Less => "done",
                        std::cmp::Ordering::Equal => "now",
                        std::cmp::Ordering::Greater => "",
                    };
                    at += 1;
                    said.push(name(c));
                    span().class("k").class(class).class_if(c == ' ', "space").text(if c == ' ' { "ˉ".into() } else { c.to_string() })
                }))
            })
            .collect();
        let read = format!("Keys: {}. {} of {at} typed", said.join(", "), self.typed);
        div()
            .class("typing")
            .id("typing")
            .attr("tabindex", "-1")
            .role("group")
            .aria(read)
            .kid(div().class("ks").attr("aria-hidden", "true").attr_if(self.layout == Layout::Zhuyin, "lang", "zh-Hant-TW").kids(groups))
    }

    fn note(&self, env: &Env, hint: Option<char>) -> &'static str {
        match (hint, self.miss) {
            (Some(' '), _) => "The space bar is the first tone.",
            (Some('v'), _) => "The letter ü is on the v key.",
            (Some(_), true) => "Not that one. The right key is marked.",
            (Some(_), false) => "A new key. It is marked this time.",
            (None, true) => "Not that one. Look at the word above.",
            (None, false) if self.layout == Layout::Pinyin && self.wanted(env).is_none() => "Now pick the word.",
            _ => "",
        }
    }

    fn bar(&self, vx: &Vx, w: &Word) -> Node<Msg> {
        let all = self.choices(vx.env);
        div().class("cands").role("group").aria("Words with this sound").kids(all.into_iter().enumerate().map(|(i, c)| {
            let code = if i == 0 { "Digit1 Numpad1 Space".into() } else { format!("Digit{0} Numpad{0}", i + 1) };
            button()
                .class("cand")
                .class_if(self.miss && c == w.w, "hint")
                .id(format!("cand-{i}"))
                .code(code)
                .aria(format!("{} {c}", i + 1))
                .kid(span().class("no").text((i + 1).to_string()))
                .kid(span().zh().text(c))
                .on_click(Msg::Pick(i))
        }))
    }
}

fn name(c: char) -> String {
    match c {
        ' ' => "first tone".into(),
        'ˊ' => "second tone".into(),
        'ˇ' => "third tone".into(),
        'ˋ' => "fourth tone".into(),
        '˙' => "neutral tone".into(),
        c => c.to_string(),
    }
}

fn face<M>(c: char, cap: Option<char>) -> Node<M> {
    let shown = if c == ' ' { "ˉ".to_string() } else { c.to_string() };
    let latin = c.is_ascii_lowercase();
    span().class("sym").class_if(latin, "latin").attr_if(!latin, "lang", "zh-Hant-TW").text(shown).kid(cap.map_or_else(empty, |l| {
        span().class("cap").attr("lang", "en").text(if l == ' ' { "Space".into() } else { l.to_uppercase().to_string() })
    }))
}

fn board(layout: Layout, hint: Option<char>) -> Node<Msg> {
    let key = |c: char, cap: Option<char>| {
        button()
            .class("key")
            .class_if(matches!(c, ' ' | 'ˊ' | 'ˇ' | 'ˋ' | '˙'), "tone")
            .class_if(hint == Some(c), "hint")
            .id(if c == ' ' { "key-space".into() } else { format!("key-{:x}", c as u32) })
            .aria(name(c))
            .kid(face(c, cap).hidden_from_readers())
            .on_click(Msg::Key(c))
    };
    let all = div().class("keys-zy").role("group").aria("Keys on the screen");
    if layout == Layout::Pinyin {
        let row = |r: &str| div().style(format!("--n:{}", r.len())).kids(r.chars().map(|c| key(c, None).hotkey(c.to_string())));
        return all.class("abc").kids(LETTERS.iter().map(|r| row(r)));
    }
    let of = |k: &Key| key(k.zhuyin, Some(k.latin)).code(k.code);
    let rows = ROWS.iter().map(|r| div().style("--n:11").kids(r.iter().map(of)));
    all.kids(rows).kid(div().style("--n:1").kid(key(' ', Some(' ')).class("bar").code(SPACE.code)))
}

ts_kit::applet!(App);
