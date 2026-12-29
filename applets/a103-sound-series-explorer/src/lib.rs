use ts_kit::lang::syllable::parse_pinyin;
use ts_kit::packs::{ComponentPack, SeriesMember, SoundSeries};
use ts_kit::pad::Fetched;
use ts_kit::prelude::*;

const ROUND: usize = 5;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub sound: String,
    pub of: Vec<String>,
    pub chosen: Vec<usize>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    run: Run,
    items: Vec<Item>,
}

pub struct App {
    pub series: Vec<SoundSeries>,
    pub run: Run,
    pub items: Vec<Item>,
    next: Vec<Item>,
    glyphs: Glyphs,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Start,
    OnlyMissed,
    Toggle(usize),
    Check,
    Strokes(Fetched),
    Next,
}

fn one(py: &str) -> Option<Syl> {
    parse_pinyin(py)?.into_iter().next()
}

pub fn rhymes(a: &str, b: &str) -> bool {
    one(a).zip(one(b)).is_some_and(|(a, b)| a.final_() == b.final_())
}

fn plain(s: &SoundSeries, zhuyin: bool) -> String {
    if zhuyin { s.zy.trim_end_matches(['ˊ', 'ˇ', 'ˋ']).to_string() } else { one(&s.py).map_or_else(String::new, |s| s.base) }
}

fn listed(of: &[&str]) -> String {
    match of {
        [] => String::new(),
        [one] => one.to_string(),
        [more @ .., last] => format!("{} and {last}", more.join(", ")),
    }
}

impl App {
    pub fn of(&self, sound: &str) -> Option<&SoundSeries> {
        self.series.iter().find(|s| s.sound == sound)
    }
    pub fn now(&self) -> (&Item, &SoundSeries) {
        let item = &self.items[self.run.at()];
        (item, self.of(&item.sound).unwrap_or(&self.series[0]))
    }
    pub fn member<'a>(s: &'a SoundSeries, c: &str) -> Option<&'a SeriesMember> {
        s.members.iter().find(|m| m.c == c)
    }

    fn item(rng: &mut Rng, s: &SoundSeries) -> Item {
        let mut of: Vec<String> = s.members.iter().map(|m| m.c.clone()).collect();
        rng.shuffle(&mut of);
        Item { sound: s.sound.clone(), of, chosen: vec![] }
    }
    fn prepare(&mut self, cx: &mut Cx<Msg>) {
        let past = pick::record_of_items(&cx.store, App::META.slug);
        let mut all: Vec<&SoundSeries> = self.series.iter().collect();
        cx.rng.shuffle(&mut all);
        all.sort_by_cached_key(|s| past.get(&s.sound).map_or(0, |n| if *n < 0 { *n } else { 1 + n }));
        let next: Vec<Item> = all.into_iter().take(ROUND).map(|s| App::item(&mut cx.rng, s)).collect();
        self.load(cx, &next);
        self.next = next;
    }
    fn load(&self, cx: &mut Cx<Msg>, items: &[Item]) {
        let all: Vec<&str> = items.iter().flat_map(|i| i.of.iter().chain([&i.sound]).map(String::as_str)).collect();
        cx.letters(all.concat());
        self.glyphs.gather(all.into_iter(), cx, Msg::Strokes);
    }
    fn begin(&mut self, items: Vec<Item>, cx: &mut Cx<Msg>) {
        self.run = Run::start(items.iter().map(|i| i.sound.clone()).collect(), cx.now);
        self.items = items;
    }

    fn check(&mut self, cx: &mut Cx<Msg>) {
        if self.run.stage != Stage::Ask {
            return;
        }
        let (item, s) = self.now();
        let sounds = |c: &String| App::member(s, c).is_some_and(|m| m.regular);
        let slips = item.of.iter().enumerate().filter(|(i, c)| item.chosen.contains(i) != sounds(c)).count();
        let of = |want: &dyn Fn(usize, &String) -> bool| -> String {
            item.of.iter().enumerate().filter(|(i, c)| want(*i, c)).map(|(_, c)| c.as_str()).collect()
        };
        let r = Scored::new(s.sound.as_str())
            .right(slips == 0)
            .error((slips > 0).then_some(ErrorType::Syllable))
            .word(&s.sound)
            .skill(Skill::Recognise)
            .with("chosen", of(&|i, _| item.chosen.contains(&i)))
            .with("expected", of(&|_, c| sounds(c)));
        let mark = match slips {
            0 => Mark::Right,
            1 => Mark::Half,
            _ => Mark::Wrong,
        };
        let ms = self.run.judge(cx, mark, "series");
        cx.result(r.ms(ms));
        cx.focus("next");
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 103,
        slug: "sound-series-explorer",
        title: "Which ones sound alike?",
        how: "These characters share a sound component. Press every character that you think is read like it, in any tone, then press Check. Some of them have changed their sound over time.",
        packs: &["components", "strokes", "strokes/index", "strokes/parts"],
        states: &["idle", "choosing", "told", "done", "error"],
        keys: &[Keys::Numbers],
        note: "",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let mut series = cx.env.pack::<ComponentPack>("components")?.series;
        series.retain(|s| s.members.len() > 2);
        if series.is_empty() {
            return Err(Fault::pack("components", "it has no characters that share a sound"));
        }
        let mut app = App { series, run: Run::default(), items: vec![], next: vec![], glyphs: Glyphs::new(&cx.env)? };
        let good = |i: &Item| {
            app.of(&i.sound).is_some_and(|s| s.members.len() == i.of.len() && s.members.iter().all(|m| i.of.contains(&m.c)))
                && i.chosen.iter().all(|c| *c < i.of.len())
        };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok())
            && s.items.iter().map(|i| &i.sound).eq(&s.run.ids)
            && s.items.is_empty() == (s.run.stage == Stage::Idle)
            && s.items.iter().all(good)
        {
            (app.run, app.items) = (s.run, s.items);
            app.run.resume(cx.now);
            app.load(cx, &app.items);
        }
        if matches!(app.run.stage, Stage::Idle | Stage::Done) {
            app.prepare(cx);
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Start => {
                let items = std::mem::take(&mut self.next);
                self.begin(items, cx);
            }
            Msg::OnlyMissed => {
                let missed: Vec<SoundSeries> = self.run.missed().into_iter().filter_map(|s| self.of(s).cloned()).collect();
                let items = missed.iter().map(|s| App::item(&mut cx.rng, s)).collect();
                self.begin(items, cx);
            }
            Msg::Toggle(i) => {
                let at = self.run.at();
                if self.run.stage == Stage::Ask && i < self.items[at].of.len() {
                    let chosen = &mut self.items[at].chosen;
                    match chosen.iter().position(|c| *c == i) {
                        Some(k) => drop(chosen.remove(k)),
                        None => chosen.push(i),
                    }
                    cx.sfx(Sfx::Pick);
                }
            }
            Msg::Check => self.check(cx),
            Msg::Strokes(f) => {
                let _ = self.glyphs.take(f);
            }
            Msg::Next => {
                if self.run.next(cx, json!({})) {
                    self.prepare(cx);
                }
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => start("Some components tell you how a character sounds. Find out how far you can trust them.", Msg::Start)
                .sign("tones")
                .view(),
            Stage::Done => {
                let row = |sound: &str| {
                    let s = self.of(sound)?;
                    let same = s.members.iter().filter(|m| m.regular).count();
                    let line = format!("{same} of {} are read {}", s.members.len(), plain(s, vx.ruby.always() == Ruby::Zhuyin));
                    Some(
                        div()
                            .class("row grow")
                            .kid(span().class("tile still mini").kid(self.glyphs.face(sound, |_, _| Ink::Accent)))
                            .kid(span().class("grow").kid(zh::mixed(&line))),
                    )
                };
                end(&self.run, Msg::Start)
                    .review("Look at these again", self.run.missed().into_iter().filter_map(row).collect())
                    .only_missed(Msg::OnlyMissed)
                    .view()
            }
            stage => self.board(vx, stage == Stage::Told),
        }
    }

    fn state(&self) -> &'static str {
        match self.run.stage {
            Stage::Idle => "idle",
            Stage::Ask => "choosing",
            Stage::Told => "told",
            Stage::Done => "done",
        }
    }

    fn save(&self) -> Value {
        json!(Saved { run: self.run.clone(), items: self.items.clone() })
    }
}

impl App {
    fn board(&self, vx: &Vx, told: bool) -> Node<Msg> {
        let (item, s) = self.now();
        let zhuyin = vx.ruby.always() == Ruby::Zhuyin;
        let lang = if zhuyin { "zh-Bopo-TW" } else { "zh-Latn" };
        let read = |zy: &str, py: &str| span().class("sound").attr("lang", lang).text(if zhuyin { zy.to_string() } else { py.to_string() });
        let cards = item.of.iter().enumerate().filter_map(|(i, c)| {
            let m = App::member(s, c)?;
            let on = item.chosen.contains(&i);
            let face = self.glyphs.face(c, |g, k| {
                let own = g.make.components.iter().find(|p| p.name == s.sound);
                if told && own.is_some_and(|p| p.strokes.contains(&k)) { Ink::Accent } else { Ink::Fg }
            });
            let (state, tag) = match (told, m.regular, on) {
                (false, _, _) => ("", ""),
                (true, true, true) => ("right", "Right"),
                (true, true, false) => ("right missed", "Read like it, not chosen"),
                (true, false, true) => ("wrong", "Not read like it"),
                (true, false, false) => ("", ""),
            };
            let name = if told { format!("{c} {} {}. {tag}", if zhuyin { &m.zy } else { &m.py }, m.en) } else { c.clone() };
            Some(
                button()
                    .class("opt")
                    .class(state)
                    .id(format!("opt-{i}"))
                    .key(format!("c{c}"))
                    .aria(name.trim_end_matches(". ").to_string())
                    .pressed(on)
                    .attr("data-hotkey", (i + 1).to_string())
                    .disabled(told)
                    .kid(span().class("glyph").kid(face))
                    .kid(when(told, || read(&m.zy, &m.py)))
                    .kid(when(told, || span().class("en").kid(zh::mixed(&m.en))))
                    .on_click(Msg::Toggle(i)),
            )
        });
        let ask = format!("Which of these are read “{}”, in any tone?", plain(s, zhuyin));
        let body = div()
            .class("scene top")
            .kid(
                div()
                    .class("source")
                    .kid(span().class("tile still mini").kid(self.glyphs.face(&s.sound, |_, _| Ink::Accent)))
                    .kid(read(&s.zy, &s.py))
                    .kid(span().class("en").kid(zh::mixed(&s.en))),
            )
            .kid(h2("").class("ask").kid(zh::mixed(&ask)))
            .kid(
                div()
                    .class("opts series")
                    .class_if(told, "told")
                    .id("series")
                    .role("group")
                    .aria("Characters with this component")
                    .kids(cards),
            );
        let n = item.chosen.len();
        let ready = || {
            let (label, look) = if n == 0 { ("None of them", "btn") } else { ("Check", "go") };
            dock("Press all that fit.", vec![btn(label).class(look).id("check").key(look).hotkey("Enter").on_click(Msg::Check)])
        };
        screen::scene(self.run.strip(), body, if told { self.verdict(zhuyin) } else { ready() })
    }

    pub fn why(&self, zhuyin: bool) -> Vec<String> {
        let (_, s) = self.now();
        let of =
            |want: &dyn Fn(&SeriesMember) -> bool| -> Vec<&str> { s.members.iter().filter(|m| want(m)).map(|m| m.c.as_str()).collect() };
        let (same, near, far) =
            (of(&|m| m.regular), of(&|m| !m.regular && rhymes(&m.py, &s.py)), of(&|m| !m.regular && !rhymes(&m.py, &s.py)));
        let n = s.members.len();
        let mut out = vec![match same.len() {
            0 => format!("None of the {n} is read {}.", plain(s, zhuyin)),
            k if k == n => format!("All {n} are read {}, so you can trust {}.", plain(s, zhuyin), s.sound),
            k => format!("{k} of {n} are read {}.", plain(s, zhuyin)),
        }];
        if !near.is_empty() {
            out.push(format!("{} only {} with {}.", listed(&near), if near.len() == 1 { "rhymes" } else { "rhyme" }, s.sound));
        }
        if !far.is_empty() {
            out.push(format!("{} {} different today.", listed(&far), if far.len() == 1 { "sounds" } else { "sound" }));
        }
        out
    }

    fn verdict(&self, zhuyin: bool) -> Node<Msg> {
        let (item, s) = self.now();
        let sounds = |c: &String| App::member(s, c).is_some_and(|m| m.regular);
        let ok = item.of.iter().enumerate().filter(|(i, c)| item.chosen.contains(i) == sounds(c)).count();
        let n = item.of.len();
        let head = if ok == n { "All right".to_string() } else { format!("{ok} of {n} right") };
        let mut v = verdict(ok == n, head);
        for line in self.why(zhuyin) {
            v = v.kid(p("").kid(zh::mixed(&line)));
        }
        v.next(if self.run.is_last() { "See the result" } else { "Next" }, Msg::Next).view()
    }
}

ts_kit::applet!(App);
