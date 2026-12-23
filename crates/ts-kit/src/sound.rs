use ts_audio::contour::Segment;
use ts_core::prelude::*;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Speaker {
    pub on: bool,

    pub plays: u32,

    pub clip: usize,
    pub failed: bool,
}

impl Speaker {
    pub fn reset(&mut self) {
        *self = Speaker::default();
    }
    pub fn play<M: 'static>(&mut self, cx: &mut Cx<M>, what: Play, wrap: impl Fn(Sound) -> M + 'static) {
        self.plays += 1;
        self.on = true;
        self.failed = false;
        self.clip = 0;
        cx.play(what, move |s| Some(wrap(s)));
    }
    pub fn stop<M: 'static>(&mut self, cx: &mut Cx<M>) {
        self.on = false;
        cx.hush();
    }

    pub fn hear(&mut self, s: &Sound) -> bool {
        match s {
            Sound::Started => {}
            Sound::At(i) => self.clip = *i,
            Sound::Ended => {
                self.on = false;
                return true;
            }
            Sound::Failed(_) => {
                self.on = false;
                self.failed = true;
                return true;
            }
        }
        false
    }

    pub fn replays(&self) -> u32 {
        self.plays.saturating_sub(1)
    }

    pub fn button<M>(&self, name: &str, if_recorded: Option<M>) -> Node<M> {
        if_recorded.map_or_else(empty, |m| self.round(name, m).hotkey(" ").id("speaker"))
    }

    pub fn small<M>(&self, name: &str, if_recorded: Option<M>) -> Node<M> {
        if_recorded.map_or_else(empty, |m| self.round(name, m).class("small"))
    }
    fn round<M>(&self, name: &str, m: M) -> Node<M> {
        button().class("speaker").class_if(self.on, "on").aria(name.to_string()).kid(icon("sound")).on_click(m)
    }

    pub fn problem<M>(&self) -> Node<M> {
        when(self.failed, || p("The sound could not be played. Press the button to try again.").class("voice"))
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Rec {
    #[default]
    Off,

    Asking,
    On {
        since: f64,
        level: f32,
    },
    Denied,
    Unsupported(String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Recorder {
    pub rec: Rec,
    pub last: Option<Recording>,
}

impl Recorder {
    pub fn is_on(&self) -> bool {
        matches!(self.rec, Rec::On { .. })
    }

    pub fn is_blocked(&self) -> bool {
        matches!(self.rec, Rec::Denied | Rec::Unsupported(_))
    }
    pub fn start<M: 'static>(&mut self, cx: &mut Cx<M>, max_ms: f64, wrap: impl Fn(Mic) -> M + 'static) {
        self.rec = Rec::Asking;
        cx.hush();
        cx.record(max_ms, move |m| Some(wrap(m)));
    }
    pub fn stop<M: 'static>(&mut self, cx: &mut Cx<M>) {
        cx.stop_recording();
    }

    pub fn hear(&mut self, m: Mic, now: f64) -> Option<Recording> {
        match m {
            Mic::Recording => self.rec = Rec::On { since: now, level: 0.0 },
            Mic::Level(l) => {
                if let Rec::On { level, .. } = &mut self.rec {
                    *level = l;
                }
            }
            Mic::Done(r) => {
                self.rec = Rec::Off;
                self.last = Some(r.clone());
                return Some(r);
            }
            Mic::Denied => self.rec = Rec::Denied,
            Mic::Unsupported(why) => self.rec = Rec::Unsupported(why),
        }
        None
    }

    pub fn view<M: Clone + 'static>(&self, start: M, stop: M) -> Node<M> {
        let on = self.is_on();
        let level = if let Rec::On { level, .. } = self.rec { level } else { 0.0 };
        div()
            .class("col mid-col")
            .kid(
                button()
                    .class("speaker rec")
                    .class_if(on, "on")
                    .id("record")
                    .hotkey("r")
                    .aria(match self.rec {
                        Rec::On { .. } => "Stop recording",
                        Rec::Asking => "Waiting for the microphone",
                        _ => "Record yourself",
                    })
                    .disabled(self.rec == Rec::Asking)
                    .kid(icon(if on { "stop" } else { "mic" }))
                    .on_click(if on { stop } else { start }),
            )
            .kid(when(on, || {
                span().class("meter").role("img").aria("Loudness").kid(el("i").style(format!("transform:scaleX({level:.2})")))
            }))
            .kid(match &self.rec {
                Rec::Asking => p("Your browser may ask to use the microphone. The recording stays on this device.").class("voice"),
                Rec::Denied => {
                    p("The microphone is blocked. Allow it for this page in your browser's settings, then press the button again.")
                        .class("badc")
                }
                Rec::Unsupported(why) => p(why.clone()).class("badc"),
                _ => empty(),
            })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ears {
    pub on: bool,

    pub partial: String,

    pub problem: Option<&'static str>,

    pub missing: bool,
}

impl Ears {
    pub fn start<M: 'static>(&mut self, cx: &mut Cx<M>, wrap: impl Fn(Heard) -> M + 'static) {
        *self = Ears { on: true, missing: self.missing, ..Ears::default() };
        cx.hush();
        cx.listen(move |h| Some(wrap(h)));
    }
    pub fn stop<M: 'static>(&mut self, cx: &mut Cx<M>) {
        cx.stop_listening();
    }

    pub fn hear(&mut self, h: Heard) -> Option<String> {
        self.on = matches!(h, Heard::Listening | Heard::Partial(_));
        self.problem = match h {
            Heard::Partial(s) => {
                self.partial = s;
                None
            }
            Heard::Final(s) => {
                self.partial.clear();
                self.problem = None;
                return Some(s);
            }
            Heard::Listening => None,
            Heard::NoSpeech => Some("Nothing was heard. Press the button and speak."),
            Heard::Denied => Some("The microphone is blocked. Allow it for this page in your browser's settings."),
            Heard::Network => Some("Speech recognition needs a network connection."),
            Heard::Unsupported => {
                self.missing = true;
                Some("This browser has no speech recognition.")
            }
        };
        None
    }

    pub fn view<M: Clone + 'static>(&self, start: M, stop: M) -> Node<M> {
        let on = self.on;
        div()
            .class("col mid-col")
            .kid(
                button()
                    .class("speaker rec")
                    .class_if(on, "on")
                    .id("ears")
                    .hotkey("r")
                    .aria(if on { "Stop listening" } else { "Answer by speaking" })
                    .disabled(self.missing)
                    .kid(icon(if on { "stop" } else { "mic" }))
                    .on_click(if on { stop } else { start }),
            )
            .kid(when(!self.partial.is_empty(), || p(self.partial.clone()).class("big").zh()))
            .kid(match self.problem {
                Some(why) => p(why).class("badc"),
                None => p("Your browser turns speech into text. It may send the sound to its maker's server.").class("voice"),
            })
    }
}

pub fn pitch<M>(model: &[Segment], learner: Option<(&[Pt], &[[f32; 2]])>, label: impl Into<Str>) -> Node<M> {
    const W: f32 = 640.0;
    const H: f32 = 300.0;
    let at = |p: &Pt| [28.0 + p[0] * (W - 56.0), H - 30.0 - (p[1] - 1.0) / 4.0 * (H - 60.0)];
    let mut ops: Vec<Draw> =
        (1..=5).map(|l| Draw::line(vec![[12.0, at(&[0.0, l as f32])[1]], [W - 12.0, at(&[0.0, l as f32])[1]]], Ink::Line, 1.5)).collect();
    for s in model {
        let pts: Vec<Pt> = s.pts.iter().map(at).collect();
        ops.push(Draw::line(pts, Ink::Faint, if s.neutral { 12.0 } else { 18.0 }).alpha(0.55));
    }
    if let Some((pts, gaps)) = learner {
        let mut part: Vec<Pt> = Vec::new();
        let split = |a: f32, b: f32| gaps.iter().any(|g| g[0] < b && g[1] > a);
        let mut last: Option<f32> = None;
        for q in pts {
            if last.is_some_and(|x| split(x, q[0])) && !part.is_empty() {
                ops.push(Draw::line(std::mem::take(&mut part), Ink::Accent, 7.0));
            }
            last = Some(q[0]);
            part.push(at(q));
        }
        if !part.is_empty() {
            ops.push(Draw::line(part, Ink::Accent, 7.0));
        }
    }
    canvas(W, H, ops).class("card pitch").aria(label)
}
