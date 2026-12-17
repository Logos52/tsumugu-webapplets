//! An applet for testing the browser check, `cargo xtask check`. It has one of everything a
//! learner can do: press, choose with a key, type, drag, draw, listen and wait. It is not in
//! the catalog.
//!
//! With the option `fault` it does one thing wrong on purpose, so that a check can be seen to
//! fail. [`App::broken`] shows the faults of the screen, and [`App::is`] asks for the others.

use ts_core::prelude::*;

const WORDS: [&str; 4] = ["我", "在圖書館", "看", "書"];
const SENTENCE: &str = "我在圖書館看書。";
/// Width and height of the drawing area in its own units.
const PAD: f32 = 1024.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Page {
    Start,
    Ask,
    Order,
    Write,
    Listen,
    Rest,
    End,
}

pub struct App {
    page: Page,
    fault: String,
    chosen: Option<usize>,
    typed: String,
    /// Numbers of the words that are in the sentence, and of those that are not yet.
    row: Vec<usize>,
    bank: Vec<usize>,
    strokes: Vec<Vec<Pt>>,
    /// A stroke is being drawn.
    down: bool,
    /// Where the arrow keys have moved the pen, while the drawing area has the focus.
    pen: Option<Pt>,
    /// When the sound that is playing began, and how far it is, 0 to 1.
    playing: Option<f64>,
    part: f32,
    heard: bool,
    right: u32,
    rounds: u64,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Start,
    Choose(usize),
    Type(String),
    Check,
    Put(usize, usize),
    Back(usize, usize),
    Down(Pt),
    Move(Vec<Pt>),
    Up,
    Focus(bool),
    /// An arrow key moves the pen by this much.
    Pen(f32, f32),
    /// A point of a stroke that is drawn with the keys.
    Point,
    Finish,
    Clear,
    Listen,
    Sound(Sound),
    GoOn,
    End,
    Again,
    Nothing,
}

impl App {
    fn new(fault: String, rounds: u64) -> App {
        App {
            page: Page::Start,
            fault,
            chosen: None,
            typed: String::new(),
            row: vec![],
            bank: vec![2, 0, 3, 1],
            strokes: vec![],
            down: false,
            pen: None,
            playing: None,
            part: 0.0,
            heard: false,
            right: 0,
            rounds,
        }
    }

    fn is(&self, fault: &str) -> bool {
        self.fault == fault
    }

    fn judge(&mut self, cx: &mut Cx<Msg>, item: &str, word: &str, right: bool) {
        self.right += u32::from(right);
        cx.sfx(if right { Sfx::Right } else { Sfx::Wrong });
        cx.announce(if right { "Right." } else { "Not right." });
        if !self.is("result") {
            cx.result(Scored::new(item).right(right).word(word));
        }
    }

    /// Faults of the first screen.
    fn broken(&self) -> Node<Msg> {
        let extra = |label: &'static str| btn(label).class("btn").on_click(Msg::Nothing);
        match self.fault.as_str() {
            "small" => extra("Small").style("min-height:30px;padding:0 18px"),
            "grey" => p("This text is too pale.").style("color:#9a9a9a"),
            "icon" => button().class("btn").aria("Pale sign").style("color:#c4c4c4").kid(icon("check")).on_click(Msg::Nothing),
            "edge" => field("Pale field", "").style("border-color:#dddddd").on_input(Msg::Type),
            "unnamed" => button().class("btn").kid(icon("check")).on_click(Msg::Nothing),
            "wide" => div().style("width:420px;height:20px;background:var(--hush)"),
            "cut" => div().style("width:120px;overflow:hidden;white-space:nowrap").text("This text is longer than its box."),
            "overlap" => div().kid(p("The first text")).kid(p("The second text").style("margin-top:-16px")),
            "covered" => div()
                .style("position:relative")
                .kid(extra("Covered"))
                .kid(div().style("position:absolute;inset:0;background:rgb(120 120 120 / .1)")),
            "ring" => extra("No ring").style("outline:none"),
            "order" => div().class("row").style("flex-direction:row-reverse").kid(extra("First")).kid(extra("Second")),
            "lang" => p("書"),
            "moving" => div().class("moving").style("width:40px;height:40px;background:var(--accent)"),
            _ => empty(),
        }
    }

    fn dock(&self, label: &'static str, ready: bool, then: Msg) -> Node<Msg> {
        div().class("dock").kid(btn(label).class("go").id("next").hotkey("Enter").disabled(!ready).on_click(then))
    }

    fn tile(&self, i: usize, in_row: bool) -> Node<Msg> {
        let there = if in_row { Msg::Back(i, usize::MAX) } else { Msg::Put(i, usize::MAX) };
        btn(WORDS[i]).class("tile").zh().id(format!("t{i}")).key(format!("t{i}")).drag(i.to_string()).on_click(there)
    }

    fn pad(&self) -> Node<Msg> {
        let half = PAD / 2.0;
        let mut ops = vec![
            Draw::line(vec![[half, 0.0], [half, PAD]], Ink::Faint, 3.0),
            Draw::line(vec![[0.0, half], [PAD, half]], Ink::Faint, 3.0),
        ];
        ops.extend(self.strokes.iter().map(|s| Draw::line(s.clone(), Ink::Fg, 28.0)));
        ops.extend(self.pen.map(|p| Draw::dot(p, 14.0, Ink::Accent)));
        let finger_is_ignored = self.is("touch");
        let mut c = canvas(PAD, PAD, ops)
            .id("pad")
            .role("application")
            .aria("Drawing area. The arrow keys move the pen, Space sets a point, and Enter ends the stroke.")
            .attr("tabindex", "0")
            .on(On::Down, move |e| (e.kind == PointerKind::Mouse || !finger_is_ignored).then(|| Msg::Down(e.last().pt())))
            .on(On::Move, |e| Some(Msg::Move(e.at.iter().map(Sample::pt).collect())))
            .on(On::Up, |_| Some(Msg::Up))
            .on(On::Focus, |_| Some(Msg::Focus(true)))
            .on(On::Blur, |_| Some(Msg::Focus(false)))
            .on_key(|e| {
                let by = if e.shift { 8.0 } else { 32.0 };
                match e.key.as_str() {
                    "ArrowLeft" => Some(Msg::Pen(-by, 0.0)),
                    "ArrowRight" => Some(Msg::Pen(by, 0.0)),
                    "ArrowUp" => Some(Msg::Pen(0.0, -by)),
                    "ArrowDown" => Some(Msg::Pen(0.0, by)),
                    " " => Some(Msg::Point),
                    "Enter" => Some(Msg::Finish),
                    _ => None,
                }
            });
        if let Some([x, y]) = self.pen {
            c = c.attr("data-pen", format!("{x},{y}"));
        }
        div().class("pad").kid(c)
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 0,
        slug: "smoke",
        title: "Smoke test",
        how: "Choose the word, put the sentence in order, draw a stroke and listen.",
        packs: &[],
        states: &["idle", "ask", "order", "write", "listen", "heard", "rest", "done", "error"],
        note: "This applet is for testing the browser check.",
    };
    const CSS: &'static str = "@keyframes turn { to { transform: rotate(1turn); } } .moving { animation: turn 1s linear infinite !important; }";

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let rounds = saved.and_then(|v| v["rounds"].as_u64()).unwrap_or(0);
        let mut me = App::new(cx.env.option("fault", String::new()), rounds);
        if me.is("forget") {
            me.rounds += 1;
        }
        if me.is("foreign") {
            // The name ends in .test, which belongs to nobody.
            cx.post("http://other.test/", "{}".into(), |_| None);
        }
        misbehave(&me.fault);
        Ok(me)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        if self.is("slow") {
            spin(60.0);
        }
        match msg {
            Msg::Start if self.is("crash") => panic!("a fault for testing"),
            Msg::Start if self.is("late") => cx.fetch_pack("tones.json", |r| r.ok().map(|_| Msg::Again)),
            Msg::Again if self.is("late") && self.page == Page::Start => self.page = Page::Ask,
            Msg::Start => self.page = Page::Ask,
            Msg::Choose(i) => self.chosen = Some(i),
            Msg::Type(t) => self.typed = t,
            Msg::Check => match self.page {
                Page::Ask => {
                    self.judge(cx, "choose", WORDS[3], self.chosen == Some(3) && self.typed.trim() == "ㄕㄨ");
                    self.page = Page::Order;
                }
                Page::Order => {
                    self.judge(cx, "order", WORDS[1], self.row == [0, 1, 2, 3]);
                    self.page = Page::Write;
                }
                _ => {
                    self.judge(cx, "write", WORDS[0], self.strokes.len() == 2);
                    self.page = Page::Listen;
                }
            },
            Msg::Put(i, at) | Msg::Back(i, at) => {
                self.row.retain(|x| *x != i);
                self.bank.retain(|x| *x != i);
                let list = if matches!(msg, Msg::Put(..)) { &mut self.row } else { &mut self.bank };
                list.insert(at.min(list.len()), i);
                cx.sfx(Sfx::Drop);
            }
            Msg::Down(p) => {
                self.strokes.push(vec![p]);
                self.down = true;
            }
            Msg::Move(p) => {
                if let (true, Some(s)) = (self.down, self.strokes.last_mut()) {
                    s.extend(p);
                }
            }
            Msg::Up => self.down = false,
            Msg::Focus(yes) => {
                self.pen = yes.then_some([PAD / 2.0, PAD / 2.0]);
                self.down = false;
            }
            Msg::Pen(x, y) => self.pen = self.pen.map(|p| [(p[0] + x).clamp(0.0, PAD), (p[1] + y).clamp(0.0, PAD)]),
            Msg::Point | Msg::Finish => {
                let Some(p) = self.pen else { return };
                match self.strokes.last_mut() {
                    Some(s) if self.down => s.push(p),
                    _ => self.strokes.push(vec![p]),
                }
                self.down = matches!(msg, Msg::Point);
            }
            Msg::Clear => self.strokes.clear(),
            Msg::Listen => {
                let clip = cx.env.clip(&cx.env.toks(SENTENCE));
                cx.play(Play::one(clip), |s| Some(Msg::Sound(s)));
            }
            Msg::Sound(Sound::Started(_)) => self.playing = Some(cx.now),
            Msg::Sound(Sound::At(_)) => {}
            Msg::Sound(_) => {
                self.playing = None;
                self.part = 1.0;
                self.heard = true;
            }
            Msg::GoOn => {
                self.page = Page::Rest;
                cx.after(1200.0, Msg::End);
            }
            Msg::End => {
                self.page = Page::End;
                self.rounds += 1;
                cx.complete(json!({ "right": self.right, "of": 3 }));
            }
            Msg::Again => *self = App::new(std::mem::take(&mut self.fault), self.rounds),
            Msg::Nothing => {}
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        let words = vx.env.toks(SENTENCE);
        // Without an id a word does not get the focus back when its card closes.
        let sentence = if self.is("word") { zh::line(&words) } else { zh::line(&words).ids("w") };
        let scene = |kids: Vec<Node<Msg>>, dock: Node<Msg>| div().class("play").kid(empty()).kid(div().class("scene").kids(kids)).kid(dock);
        match self.page {
            Page::Start => div().class("start").kids([
                p("One of everything a learner can do.").class("lead"),
                sentence.view(vx),
                btn("Start").class("go").id("start").hotkey("Enter").attr_if(self.is("tab"), "tabindex", "-1").on_click(Msg::Start),
                self.broken(),
            ]),
            Page::Ask => scene(
                vec![
                    p("Which word means \"book\"?").class("ask"),
                    div().class("opts").kids(WORDS.iter().enumerate().map(|(i, w)| {
                        let chosen = self.chosen == Some(i);
                        btn(*w).class("opt").zh().id(format!("o{i}")).hotkey((i + 1).to_string()).pressed(chosen).on_click(Msg::Choose(i))
                    })),
                    label().class("field wide").kid(span().text("Its sound in zhuyin")).kid(
                        field("Its sound in zhuyin", self.typed.clone()).id("typed").attr("lang", "zh-Hant-TW").on_input(Msg::Type),
                    ),
                ],
                self.dock("Check", self.chosen.is_some() && !self.typed.is_empty(), Msg::Check),
            ),
            Page::Order => scene(
                vec![
                    p("I read in the library.").class("ask"),
                    div()
                        .class("rail zone")
                        .id("row")
                        .attr("data-hint", "Put the words here")
                        .attr("data-flip", "")
                        .attr("data-ordered", "")
                        .role("group")
                        .aria("Your sentence")
                        .zone("row", |e| e.payload.parse().ok().map(|i| Msg::Put(i, e.index)))
                        .kids(self.row.iter().map(|i| self.tile(*i, true))),
                    div()
                        .class("bank zone")
                        .id("bank")
                        .attr("data-flip", "")
                        .role("group")
                        .aria("Words")
                        .zone("bank", |e| e.payload.parse().ok().map(|i| Msg::Back(i, e.index)))
                        .kids(self.bank.iter().map(|i| self.tile(*i, false))),
                ],
                self.dock("Check", self.bank.is_empty(), Msg::Check),
            ),
            Page::Write => scene(
                vec![
                    p("Draw two strokes.").class("ask"),
                    self.pad(),
                    btn("Clear").class("quiet").id("clear").disabled(self.strokes.is_empty()).on_click(Msg::Clear),
                ],
                self.dock("Check", !self.strokes.is_empty(), Msg::Check),
            ),
            Page::Listen => scene(
                vec![
                    button().class("speaker").id("hear").aria("Play the sentence").hotkey(" ").kid(icon("sound")).on_click(Msg::Listen),
                    div()
                        .class("bar-time")
                        .attr("data-playback", "")
                        .kid(el("i").style(format!("transform:scaleX({:.3})", self.part))),
                ],
                self.dock("Go on", self.heard, Msg::GoOn),
            ),
            Page::Rest => scene(vec![p("One moment.").class("ask")], empty()),
            Page::End => div().class("end").kids([
                p(format!("{} of 3 right", self.right)).class("score"),
                btn("Again").class("go").id("again").focus_here().hotkey("Enter").on_click(Msg::Again),
            ]),
        }
    }

    fn state(&self) -> &'static str {
        match self.page {
            Page::Start => "idle",
            Page::Ask => "ask",
            Page::Order => "order",
            Page::Write => "write",
            Page::Listen if self.heard => "heard",
            Page::Listen => "listen",
            Page::Rest => "rest",
            Page::End => "done",
        }
    }

    fn save(&self) -> Value {
        json!({ "rounds": self.rounds })
    }

    fn animating(&self) -> bool {
        self.playing.is_some() || self.is("canvas") && self.page == Page::Write || self.is("jank")
    }

    fn tick(&mut self, cx: &mut Cx<Msg>) {
        if self.is("jank") {
            spin(25.0);
        }
        if self.is("canvas") {
            let a = (cx.now % 2000.0 / 2000.0 * std::f64::consts::TAU) as f32;
            self.pen = Some([PAD / 2.0 + 300.0 * a.cos(), PAD / 2.0 + 300.0 * a.sin()]);
        }
        if let Some(from) = self.playing {
            // The sentence takes about two seconds. The sound itself says when it ends.
            self.part = ((cx.now - from) / 2200.0).min(1.0) as f32;
        }
    }
}

ts_core::applet!(App);

/// Faults that reach past the applet to the page around it.
#[cfg(target_arch = "wasm32")]
fn misbehave(fault: &str) {
    use ts_core::web::{js, web_sys as w};
    match fault {
        "console" => js::log_error("a message for testing"),
        "outside" => {
            if let Some(b) = js::doc().body() {
                let _ = b.style().set_property("color", "red");
            }
        }
        "twice" => {
            let options = js::object(&[("cache", "no-store".into())]);
            js::call(&js::win(), "fetch", &[js::module_url().into(), options]);
        }
        "ready" => {
            let init = w::CustomEventInit::new();
            init.set_bubbles(true);
            if let (Ok(Some(host)), Ok(e)) =
                (js::doc().query_selector("[data-state]"), w::CustomEvent::new_with_event_init_dict("applet:ready", &init))
            {
                let _ = host.dispatch_event(&e);
            }
        }
        _ => {}
    }
}
#[cfg(not(target_arch = "wasm32"))]
fn misbehave(_fault: &str) {}

/// Keeps the processor busy.
#[cfg(target_arch = "wasm32")]
fn spin(ms: f64) {
    let end = ts_core::web::js::now() + ms;
    while ts_core::web::js::now() < end {}
}
#[cfg(not(target_arch = "wasm32"))]
fn spin(_ms: f64) {}
