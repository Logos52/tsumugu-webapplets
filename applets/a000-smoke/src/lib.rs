//! Tries every part of the runtime.
use serde_json::{Value, json};
use ts_core::prelude::*;

pub struct App {
    clicks: u32,
    text: String,
    row: Vec<usize>,
    bank: Vec<usize>,
    ink: Vec<Vec<Pt>>,
    down: bool,
    sound: String,
    spin: f32,
    turning: bool,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Click,
    Text(String),
    Put(usize, usize),
    Back(usize),
    Down(Pt),
    Move(Vec<Pt>),
    Up,
    Play,
    Sound(String),
    Turn,
}

const WORDS: [&str; 5] = ["我", "明天", "在圖書館", "看", "書"];

impl Applet for App {
    type Msg = Msg;
    const META: Meta =
        Meta { no: 0, slug: "smoke", title: "Smoke test", how: "Press everything.", packs: &["sentences"], states: &["idle"], note: "" };

    fn init(_cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let clicks = saved.and_then(|v| v["clicks"].as_u64()).unwrap_or(0) as u32;
        Ok(App {
            clicks,
            text: String::new(),
            row: vec![],
            bank: (0..5).collect(),
            ink: vec![],
            down: false,
            sound: "silent".into(),
            spin: 0.0,
            turning: false,
        })
    }
    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Click => {
                self.clicks += 1;
                cx.sfx(Sfx::Right);
                cx.fx(Fx::Stamp { at: "click".into(), text: "甲上".into() });
                cx.fx(Fx::Burst { at: "click".into(), ink: Ink::Warn });
                cx.announce(format!("Pressed {} times", self.clicks));
            }
            Msg::Text(t) => self.text = t,
            Msg::Put(i, at) => {
                self.row.retain(|x| *x != i);
                self.bank.retain(|x| *x != i);
                self.row.insert(at.min(self.row.len()), i);
                cx.sfx(Sfx::Drop);
            }
            Msg::Back(i) => {
                self.row.retain(|x| *x != i);
                if !self.bank.contains(&i) {
                    self.bank.push(i);
                }
            }
            Msg::Down(p) => {
                self.ink.push(vec![p]);
                self.down = true;
            }
            Msg::Move(p) => {
                if self.down
                    && let Some(s) = self.ink.last_mut()
                {
                    s.extend(p);
                }
            }
            Msg::Up => self.down = false,
            Msg::Play => {
                let toks = cx.env.toks("你好");
                let clip = cx.env.clip(&toks);
                cx.play(Play::one(clip), |s| Some(Msg::Sound(format!("{s:?}"))));
            }
            Msg::Sound(s) => self.sound = s,
            Msg::Turn => self.turning = !self.turning,
        }
    }
    fn view(&self, vx: &Vx) -> Node<Msg> {
        let toks = vx.env.toks("我 明天 跟 朋友 去 圖書館 看 書 。");
        let tile = |i: usize| btn(WORDS[i]).class("tile").zh().key(format!("t{i}")).drag(i.to_string()).on_click(Msg::Put(i, 99));
        div().class("stack").kids([
            zh::cells("圖書館", &zh::syl(vx.env, "圖書館"), vx.ruby),
            p("").kid(zh::line(&toks).view(vx)),
            div().class("row").kids([
                btn(format!("Pressed {}", self.clicks)).id("click").class("go").on_click(Msg::Click),
                btn("Play").class("btn").on_click(Msg::Play),
                btn(if self.turning { "Stop" } else { "Spin" }).class("quiet").on_click(Msg::Turn),
                span().id("sound").text(self.sound.clone()),
            ]),
            field("Type here", self.text.clone()).on_input(Msg::Text),
            p(format!("You typed: {}", self.text)).id("echo"),
            div()
                .class("rail zone")
                .attr("data-hint", "Put the words here")
                .attr("data-flip", "")
                .attr("data-ordered", "")
                .aria("Your sentence")
                .zone("row", |e| e.payload.parse().ok().map(|i| Msg::Put(i, e.index)))
                .kids(self.row.iter().map(|i| tile(*i))),
            div()
                .class("bank zone")
                .attr("data-flip", "")
                .aria("Words")
                .zone("bank", |e| e.payload.parse().ok().map(Msg::Back))
                .kids(self.bank.iter().map(|i| tile(*i))),
            div().class("pad").kid(
                canvas(300.0, 300.0, {
                    let mut ops = vec![
                        Draw::line(vec![[150.0, 0.0], [150.0, 300.0]], Ink::Faint, 1.0),
                        Draw::line(vec![[0.0, 150.0], [300.0, 150.0]], Ink::Faint, 1.0),
                        Draw::dot([150.0 + 100.0 * self.spin.cos(), 150.0 + 100.0 * self.spin.sin()], 12.0, Ink::Accent),
                    ];
                    ops.extend(self.ink.iter().map(|s| Draw::line(s.clone(), Ink::Fg, 8.0)));
                    ops
                })
                .aria("Drawing area")
                .on(On::Down, |e| Some(Msg::Down(e.last().pt())))
                .on(On::Move, |e| Some(Msg::Move(e.at.iter().map(Sample::pt).collect())))
                .on(On::Up, |_| Some(Msg::Up)),
            ),
        ])
    }
    fn state(&self) -> &'static str {
        "idle"
    }
    fn save(&self) -> Value {
        json!({ "clicks": self.clicks })
    }
    fn animating(&self) -> bool {
        self.turning
    }
    fn tick(&mut self, cx: &mut Cx<Msg>) {
        self.spin = (cx.now % 6283.0) as f32 * 0.002;
    }
}

ts_core::applet!(App);
