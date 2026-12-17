//! How sure the learner was against how often they were right, over all answers in the log.

use crate::{Msg, reading, syl};
use ts_kit::prelude::*;

/// The four counts of the table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    pub sure_right: usize,
    pub sure_wrong: usize,
    pub unsure_right: usize,
    pub unsure_wrong: usize,
}

impl Counts {
    pub fn add(&mut self, c: Confidence, right: bool) {
        *match (c, right) {
            (Confidence::Sure, true) => &mut self.sure_right,
            (Confidence::Sure, false) => &mut self.sure_wrong,
            (Confidence::Unsure, true) => &mut self.unsure_right,
            (Confidence::Unsure, false) => &mut self.unsure_wrong,
        } += 1;
    }
    pub fn all(&self) -> usize {
        self.sure_right + self.sure_wrong + self.unsure_right + self.unsure_wrong
    }
}

/// Every answer of this applet in the learner's log, oldest first.
fn answers<'a>(env: &'a Env, log: &'a [AppletResult]) -> impl DoubleEndedIterator<Item = (Confidence, bool)> + 'a {
    log.iter().filter(|r| r.applet == env.meta.slug).filter_map(|r| Some((r.confidence?, r.correct?)))
}

fn count(of: impl Iterator<Item = (Confidence, bool)>) -> Counts {
    let mut c = Counts::default();
    of.for_each(|(sure, right)| c.add(sure, right));
    c
}

pub fn counts(env: &Env, store: &Store) -> Counts {
    count(answers(env, &store.log()))
}

/// A word whose tone was wrong although the learner was sure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SureTone {
    pub w: String,
    /// The right reading and the ones that were chosen, in zhuyin.
    pub expected: String,
    pub chosen: BTreeSet<String>,
    pub times: usize,
}

/// Words with a tone that was wrong although the learner was sure, the latest first.
pub fn sure_tones(env: &Env, store: &Store) -> Vec<SureTone> {
    let mut out: Vec<SureTone> = Vec::new();
    for r in store.log().iter().rev().filter(|r| r.applet == env.meta.slug) {
        let hit = r.confidence == Some(Confidence::Sure) && r.correct == Some(false) && r.error_type == Some(ErrorType::Tone);
        let (true, Some(w), Some(expected), Some(chosen)) = (hit, r.note("word"), r.note("expected"), r.note("chosen")) else { continue };
        match out.iter_mut().find(|t| t.w == w) {
            Some(t) => {
                t.times += 1;
                t.chosen.insert(chosen.into());
            }
            None => out.push(SureTone { w: w.into(), expected: expected.into(), chosen: BTreeSet::from([chosen.into()]), times: 1 }),
        }
    }
    out
}

fn share(label: &'static str, right: usize, wrong: usize) -> Node<Msg> {
    let n = right + wrong;
    let part = right as f32 / n.max(1) as f32;
    let said = if n == 0 { "no answers yet".to_string() } else { format!("{right} of {n} right") };
    div()
        .kid(span().text(label))
        .kid(span().class("track").hidden_from_readers().kid(el("i").style(format!("width:{:.1}%", part * 100.0))))
        .kid(span().class("num").text(said))
}

/// Two bars: how many were right when sure, and when unsure.
pub fn summary(c: &Counts) -> Node<Msg> {
    div().class("bars").kid(share("When sure", c.sure_right, c.sure_wrong)).kid(share("When unsure", c.unsure_right, c.unsure_wrong))
}

pub fn view(vx: &Vx, back: Msg) -> Node<Msg> {
    let log = vx.store.log();
    let c = count(answers(vx.env, &log));
    let last = count(answers(vx.env, &log).rev().take(LAST));
    let row = |name: &'static str, right: (usize, &'static str), wrong: (usize, &'static str)| {
        let cell = |(n, id): (usize, &'static str)| td().id(id).class_if(n == 0, "none").text(n.to_string());
        tr().kid(th().attr("scope", "row").text(name)).kid(cell(right)).kid(cell(wrong))
    };
    let head = |s: &'static str| th().attr("scope", "col").text(s);
    let table = table()
        .class("quad")
        .aria("Number of answers")
        .kid(thead().kid(tr().kid(td().text("")).kid(head("Right")).kid(head("Wrong"))))
        .kid(tbody().kid(row("Sure", (c.sure_right, "sure-right"), (c.sure_wrong, "sure-wrong"))).kid(row(
            "Unsure",
            (c.unsure_right, "unsure-right"),
            (c.unsure_wrong, "unsure-wrong"),
        )));
    let tones = sure_tones(vx.env, vx.store);
    let ruby = vx.ruby.always();
    let item = |t: &SureTone| {
        let en = vx.env.word(&t.w).map(|w| w.en.clone()).unwrap_or_else(|| vx.env.gloss(&Tok::new(&t.w)));
        let line = |label: &'static str, of: Vec<&String>, class: &str| {
            let all = of.into_iter().map(|r| reading(&syl(r), ruby).class(class));
            div().class("chose").kid(span().text(label)).kids(all)
        };
        let mut chose = line("You chose ", t.chosen.iter().collect(), "badc");
        if t.times > 1 {
            chose = chose.kid(span().class("muted").text(format!("{} times", t.times)));
        }
        let tok = Tok { zy: Some(t.expected.clone()), ..Tok::new(&t.w) };
        li().kid(zh::line(&[tok]).ruby(Ruby::None).view(vx).class("small")).kid(div().class("grow").kid(p(en)).kid(chose).kid(line(
            "The reading is ",
            vec![&t.expected],
            "okc",
        )))
    };
    let list = if tones.is_empty() {
        p(if c.all() == 0 { "Play a round first." } else { "None so far." }).class("muted")
    } else {
        ul().class("list").id("sure-tones").kids(tones.iter().map(item))
    };
    let recent = when(c.all() > LAST, || div().class("wide stack").kid(h3(format!("Your last {LAST} answers"))).kid(summary(&last)));
    let body = div()
        .class("scene top")
        .kid(h2("How sure you were, and how often you were right").id("counts").attr("tabindex", "-1"))
        .kid(table)
        .kid(when(c.all() > 0, || div().class("wide stack").kid(h3(format!("All {} answers", c.all()))).kid(summary(&c))))
        .kid(recent)
        .kid(div().class("wide stack").kid(h3("Wrong tones that you were sure of")).kid(list));
    screen::scene(div(), body, dock("", vec![btn("Back").class("go").id("back").hotkey("Enter").focus_here().on_click(back)]))
}

/// How many of the latest answers are shown apart, so that a change over time can be seen.
const LAST: usize = 10;
