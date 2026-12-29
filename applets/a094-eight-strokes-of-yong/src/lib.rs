use ts_kit::brushwork::{self, Brush, HOW};
use ts_kit::ink::grid::GridKind;
use ts_kit::ink::matcher::{Opts, StrokeVerdict, grade_stroke};
use ts_kit::lang::syllable::parse_zhuyin;
use ts_kit::pad::{Did, SIDE, Written, full, grid, told};
use ts_kit::prelude::*;

mod strokes;
pub use strokes::{EIGHT, Named, WHOLE, eight};

const YONG: &str = "永";
const HELP_AFTER: u32 = 2;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Now {
    pub alone: bool,
    pub misses: u32,
    pub since_gray: u32,
    pub written: Written,
    ink: Vec<Vec<[i16; 2]>>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    run: Run,
    now: Now,
}

pub struct App {
    pub run: Run,
    pub now: Now,
    pub eight: Rc<Glyph>,
    pub brush: Brush,
    whole: Rc<Glyph>,
    pad: Pad,
    pub quiz: Option<Quiz>,
    pub said: Option<String>,
    leniency: f32,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Start,
    OnlyMissed,
    Pad(PadMsg),
    Again,
    Hint,
    Next,
}

fn name(vx: &Vx, zh: (&str, &str)) -> Node<Msg> {
    span().class("line zh").zh().kid(zh::chars(zh.0, &parse_zhuyin(zh.1).unwrap_or_default(), vx.ruby))
}

impl App {
    pub fn at(&self) -> usize {
        self.run.ids.get(self.run.at()).map_or(0, |id| EIGHT.iter().position(|n| n.id == id).unwrap_or(EIGHT.len()))
    }
    fn stroke(&self) -> Option<(usize, &'static Named)> {
        let k = self.at();
        EIGHT.get(k).map(|n| (k, n))
    }
    pub fn gray(&self) -> bool {
        !self.now.alone || self.now.since_gray >= HELP_AFTER
    }

    fn begin(&mut self, ids: Vec<String>, cx: &mut Cx<Msg>) {
        self.run = Run::start(ids, cx.now);
        self.open(cx);
    }
    fn open(&mut self, cx: &mut Cx<Msg>) {
        self.now = Now::default();
        self.set_up(cx);
    }
    fn set_up(&mut self, cx: &mut Cx<Msg>) {
        (self.pad, self.said, self.quiz) = (brushwork::pad(), None, None);
        if self.stroke().is_some() {
            self.pad.load(&self.now.ink);
            self.show(cx);
        } else {
            self.brush.stop();
            let q = Quiz::new(self.whole.clone(), self.leniency).help_after(HELP_AFTER);
            self.quiz = Some(q.own_ink(brushwork::pad(), &self.now.ink).resume(self.now.written.clone()));
        }
    }
    fn show(&mut self, cx: &mut Cx<Msg>) {
        let k = self.at();
        self.brush.play(k, cx.now, cx.still);
    }

    fn wrote(&mut self, pts: &[Pt], cx: &mut Cx<Msg>) {
        let Some((k, n)) = self.stroke() else { return };
        let verdict = grade_stroke(pts, &self.eight.data, k, &Opts { leniency: self.leniency, ..Opts::default() });
        if verdict == StrokeVerdict::Correct {
            self.said = None;
            cx.buzz(10);
            if !self.now.alone {
                self.now.alone = true;
                self.pad.clear();
                cx.sfx(Sfx::Tick);
                cx.announce("Right. Now write it without the blue shape.");
                return;
            }
            let mark = if self.now.misses == 0 { Mark::Right } else { Mark::Half };
            let ms = self.run.judge(cx, mark, "pad");
            cx.result(Scored::new(n.id).right(true).skill(Skill::Trace).ms(ms).with("mistakes", self.now.misses));
            cx.focus("next");
            return;
        }
        self.pad.undo();
        self.now.misses += 1;
        if self.now.alone {
            self.now.since_gray += 1;
        }
        let say = match verdict {
            StrokeVerdict::WrongDirection => "That is the right line, the other way around. Start at the other end.".into(),
            StrokeVerdict::WrongOrder { matches } if matches != k => {
                format!("That looks like the {}. {}", EIGHT[matches].name.to_lowercase(), n.tip)
            }
            _ => format!("Not quite. {}", n.tip),
        };
        cx.sfx(Sfx::Wrong);
        cx.announce(say.clone());
        self.said = Some(say);
    }

    fn finished(&mut self, did: Did, cx: &mut Cx<Msg>) {
        self.said = match did {
            Did::Right { .. } => None,
            Did::Wrong { say, .. } => Some(say),
        };
        let Some(q) = self.quiz.as_ref().filter(|q| q.done()) else { return };
        let ms = self.run.judge(cx, q.mark(), "pad");
        cx.result(q.report(Scored::new(WHOLE)).ms(ms).word(YONG));
        cx.focus("next");
    }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 94,
        slug: "eight-strokes-of-yong",
        title: "The eight basic strokes",
        how: "Eight basic brush strokes meet in one character. Watch the brush write a stroke, write it over the blue shape, then once more without it. At the end you write the whole character.",
        packs: &["strokes"],
        states: &["idle", "tracing", "alone", "mistake", "complete", "done", "error"],
        keys: &[Keys::Pen],
        note: "",
    };
    const CSS: &'static str = concat!(include_str!("../../../crates/ts-kit/src/brushwork.css"), include_str!("style.css"));

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let glyphs = Glyphs::new(&cx.env)?;
        let none = || Fault::pack("strokes", "it has no strokes for this character");
        let whole = glyphs.get(YONG).ok_or_else(none)?;
        let eight = eight(&whole).ok_or_else(none)?;
        let leniency = cx.env.option("leniency", 1.0);
        let brush = Brush::new(eight.clone());
        let (run, now) = (Run::default(), Now::default());
        let mut app = App { run, now, eight, brush, whole, pad: brushwork::pad(), quiz: None, said: None, leniency };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok())
            && s.run.ids.iter().all(|id| id == WHOLE || EIGHT.iter().any(|n| n.id == id))
        {
            (app.run, app.now) = (s.run, s.now);
            app.run.resume(cx.now);
            if matches!(app.run.stage, Stage::Ask | Stage::Told) {
                app.set_up(cx);
            }
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Start => self.begin(EIGHT.iter().map(|n| n.id).chain([WHOLE]).map(String::from).collect(), cx),
            Msg::OnlyMissed => {
                let missed = self.run.missed().into_iter().map(String::from).collect();
                self.begin(missed, cx);
            }
            Msg::Pad(m) => {
                if let Some(q) = &mut self.quiz {
                    if let Some(did) = q.update(m, cx) {
                        self.finished(did, cx);
                    }
                } else if let Some(pts) = self.pad.update(m, cx) {
                    self.wrote(&pts, cx);
                }
            }
            Msg::Again => {
                self.said = None;
                self.show(cx);
            }
            Msg::Hint => {
                if let Some(q) = &mut self.quiz {
                    q.show(cx);
                }
            }
            Msg::Next => {
                if self.run.next(cx, json!({})) {
                    (self.now, self.quiz) = (Now::default(), None);
                    self.pad.clear();
                } else {
                    self.open(cx);
                }
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => {
                start("One character holds the eight basic strokes of the brush. Write them one by one, then all together.", Msg::Start)
                    .scene(canvas(SIDE, SIDE, self.eight.all(full(), Ink::Fg)).class("face-of").role("img").aria("The character 永"))
                    .kid(p(HOW).class("muted"))
                    .view()
            }
            Stage::Done => {
                let row = |id: &str| match EIGHT.iter().find(|n| n.id == id) {
                    Some(n) => div().class("again").kid(name(vx, n.zh)).kid(span().text(n.name)),
                    None => div().class("again").kid(name(vx, (YONG, "ㄩㄥˇ"))).kid(span().text("the whole character")),
                };
                end(&self.run, Msg::Start)
                    .review("Write these again", self.run.missed().into_iter().map(row).collect())
                    .only_missed(Msg::OnlyMissed)
                    .view()
            }
            stage => {
                let told = stage == Stage::Told;
                let (body, foot) = match (self.stroke(), &self.quiz) {
                    (Some((k, n)), _) => (self.one(vx, k, n, told), self.under_one(vx, n, told)),
                    (None, Some(q)) => (self.all(vx, q, told), self.under_all(q, told)),
                    _ => (empty(), empty()),
                };
                screen::scene(self.run.strip(), div().class("scene top").kid(body), foot)
            }
        }
    }

    fn state(&self) -> &'static str {
        match (self.run.stage, &self.said) {
            (Stage::Idle, _) => "idle",
            (Stage::Told, _) => "complete",
            (Stage::Done, _) => "done",
            (Stage::Ask, Some(_)) => "mistake",
            (Stage::Ask, _) if self.now.alone || self.quiz.is_some() => "alone",
            (Stage::Ask, _) => "tracing",
        }
    }

    fn save(&self) -> Value {
        let mut now = self.now.clone();
        if let Some(q) = &self.quiz {
            now.written = q.written();
        }
        now.ink = self.quiz.as_ref().map_or(&self.pad, |q| &q.pad).save();
        json!(Saved { run: self.run.clone(), now })
    }

    fn animating(&self) -> bool {
        self.brush.playing() || self.quiz.as_ref().is_some_and(Quiz::animating)
    }
    fn tick(&mut self, cx: &mut Cx<Msg>) {
        self.brush.tick(cx.now);
        if let Some(q) = &mut self.quiz {
            q.tick(cx.now);
        }
    }
}

fn cap(s: &'static str) -> Node<Msg> {
    span().class("cap").hidden_from_readers().text(s)
}

impl App {
    fn one(&self, vx: &Vx, k: usize, n: &'static Named, told: bool) -> Node<Msg> {
        let at = full();
        let g = &self.eight;
        let mut under = grid(GridKind::Tian, 0.0, 0.0, SIDE);
        under.extend(g.strokes(k + 1..g.count(), at, Ink::Line).into_iter().map(|d| d.alpha(0.55)));
        under.extend(g.strokes(0..k, at, Ink::Line));
        if self.gray() && !told {
            under.push(g.stroke(k, at, Ink::Accent).alpha(0.3));
        }
        let over = if self.gray() && !told && !self.pad.is_drawing() { g.arrow(k, at, Ink::Accent) } else { vec![] };
        let label = if self.gray() {
            format!("Write the {} over the blue shape", n.name.to_lowercase())
        } else {
            format!("Write the {}", n.name.to_lowercase())
        };
        let yours = self.pad.view(!told, label, under, over, Msg::Pad);
        let yours = if told { yours.id("pad") } else { yours };
        let about = div().class("about").kid(h2(n.name).class("ask")).kid(name(vx, n.zh)).kid(p(n.tip).class("tip muted"));
        div()
            .class("pair")
            .kid(about)
            .kid(
                div()
                    .class("model")
                    .kid(self.brush.view(vx, format!("The model: the {}", n.name.to_lowercase())).id("model"))
                    .kid(cap("The model")),
            )
            .kid(div().class("yours").kid(yours).kid(cap("Yours")))
    }

    fn under_one(&self, vx: &Vx, n: &'static Named, told: bool) -> Node<Msg> {
        if told {
            let old =
                p("Its old name in this character is ").kid(name(vx, (n.old.0, n.old.1))).kid(span().text(format!(", “{}”.", n.old.2)));
            let head = if self.now.misses == 0 { "Right".to_string() } else { "Right, after another try".into() };
            return verdict(Told::Ok, head).kid(old).next(if self.run.is_last() { "See the result" } else { "Next" }, Msg::Next).view();
        }
        let again = btn("Show it again").class("btn").id("again").hotkey("h").on_click(Msg::Again);
        match &self.said {
            Some(say) => verdict(Told::Bad, say.clone()).button(again).view(),
            None => dock(if self.now.alone { "Now without the blue stroke" } else { "Write the blue stroke" }, vec![again]),
        }
    }

    fn all(&self, vx: &Vx, q: &Quiz, told: bool) -> Node<Msg> {
        let about = div()
            .class("about")
            .kid(h2("The whole character").class("ask"))
            .kid(name(vx, (YONG, "ㄩㄥˇ")))
            .kid(p("“Forever”. The brush leaves the paper only five times: the horizontal, the vertical and the hook are one stroke, and so are the rising and the long left-falling one.").class("tip muted"));
        let yours = q.view(vx, !told, "Write the whole character", &Under::default(), Msg::Pad);
        let model = when(told, || {
            let ops = grid(GridKind::Tian, 0.0, 0.0, SIDE).into_iter().chain(self.whole.all(full(), Ink::Fg)).collect();
            div().class("model").kid(div().class("pad").kid(canvas(SIDE, SIDE, ops).role("img").aria("The model"))).kid(cap("The model"))
        });
        div().class("pair").class_if(!told, "single").kid(about).kid(model).kid(div().class("yours").kid(yours).kid(cap("Yours")))
    }

    fn under_all(&self, q: &Quiz, is_told: bool) -> Node<Msg> {
        if is_told {
            let (kind, head) = told(q.glyph.count(), q.clean(), q.mark());
            return verdict(kind, head).next("See the result", Msg::Next).view();
        }
        let hint = btn("Show the next stroke").class("btn").id("hint").hotkey("h").on_click(Msg::Hint);
        match &self.said {
            Some(say) => verdict(Told::Bad, say.clone()).button(hint).view(),
            None => dock(q.glyph.make.plain(q.next()), vec![hint]),
        }
    }
}

ts_kit::applet!(App);
