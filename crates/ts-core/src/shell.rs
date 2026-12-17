//! The frame every applet has: title bar, how to play, settings, dictionary card,
//! spoken messages, and the error and loading screens.

use crate::app::*;
use crate::engine::Root;
use crate::node::*;
use crate::store::{Prefs, Status, Store, WordNote};
use crate::types::*;
use crate::zh;
use ts_packs::Tok;

#[derive(Clone, Debug, PartialEq)]
pub enum ShellMsg {
    Help,
    Settings,
    Close,
    /// The Escape key: puts down what is picked up, else closes the card or panel.
    Escape,
    Ruby(Ruby),
    Theme(Theme),
    Sound(bool),
    Export,
    /// The text of the chosen file.
    Import(String),
    /// Erase this applet's progress. The first press asks again.
    Erase,
    Card(WordTap),
    CardSay,
    CardStatus(Status),
    /// `None` goes back to the general choice.
    CardRuby(Option<Ruby>),
    Pick(String),
    Unpick,
    /// Load the applet again after an error.
    Retry,
}

#[derive(Clone, Debug, Default, PartialEq)]
enum Open {
    #[default]
    Nothing,
    Help,
    Settings,
    Card(WordTap),
}

#[derive(Default)]
pub struct Shell {
    pub prefs: Prefs,
    /// Set by the host page or by the learner in this session. It goes before `prefs`.
    ruby: Option<Ruby>,
    theme: Option<Theme>,
    pub picked: Option<String>,
    open: Open,
    /// Where the focus was before a panel opened.
    back: Option<String>,
    sure: bool,
    note: String,
    /// The last spoken message. The number makes a repeated message count as new.
    said: (String, u32),
}

pub struct Did<M> {
    pub effects: Vec<Effect<Root<M>>>,
    pub card: Option<CardEvent>,
    pub erase: bool,
    pub reload: bool,
}

impl Shell {
    pub(crate) fn begin(&mut self, store: &Store, config: &Config) {
        let said = self.said.1;
        *self = Shell { prefs: store.prefs(), ruby: config.ruby, theme: config.theme, ..Shell::default() };
        self.said.1 = said;
    }
    pub fn ruby(&self) -> Ruby {
        self.ruby.or(self.prefs.ruby).unwrap_or_default()
    }
    pub fn theme(&self) -> Theme {
        self.theme.or(self.prefs.theme).unwrap_or_default()
    }
    pub fn announce(&mut self, s: String) {
        self.said = (s, self.said.1 + 1);
    }
    /// The last message for the screen reader.
    pub fn said(&self) -> &str {
        &self.said.0
    }
    /// Nothing is open and nothing is picked up.
    pub fn is_calm(&self) -> bool {
        self.open == Open::Nothing && self.picked.is_none()
    }
    /// The word whose dictionary card is open.
    pub fn card_word(&self) -> Option<&str> {
        match &self.open {
            Open::Card(t) => Some(&t.w),
            _ => None,
        }
    }

    pub fn update<M: 'static>(&mut self, m: ShellMsg, store: &Store, env: Option<&Env>, now: f64) -> Did<M> {
        let mut did = Did { effects: vec![], card: None, erase: false, reload: false };
        let focus = |id: &str| Effect::Focus(id.to_string());
        if !matches!(m, ShellMsg::Erase) {
            self.sure = false;
        }
        match m {
            ShellMsg::Help | ShellMsg::Settings => {
                let (want, button, panel) =
                    if m == ShellMsg::Help { (Open::Help, "ts-help", "ts-panel") } else { (Open::Settings, "ts-settings", "ts-panel") };
                if self.open == want {
                    self.open = Open::Nothing;
                    did.effects.push(focus(button));
                } else {
                    self.open = want;
                    self.back = Some(button.into());
                    self.note.clear();
                    did.effects.push(focus(panel));
                }
            }
            ShellMsg::Close => self.close(&mut did),
            ShellMsg::Escape => {
                if self.picked.take().is_none() {
                    self.close(&mut did);
                } else {
                    self.announce("Put down.".into());
                }
            }
            ShellMsg::Ruby(r) => {
                self.ruby = Some(r);
                self.prefs.ruby = Some(r);
                store.set_prefs(self.prefs);
            }
            ShellMsg::Theme(t) => {
                self.theme = Some(t);
                self.prefs.theme = Some(t);
                store.set_prefs(self.prefs);
            }
            ShellMsg::Sound(on) => {
                self.prefs.sound = on;
                store.set_prefs(self.prefs);
                if on {
                    did.effects.push(Effect::Sfx(Sfx::Right));
                }
            }
            ShellMsg::Export => {
                let day = crate::time::iso(now);
                did.effects.push(Effect::Download {
                    name: format!("tsumugu-applets-{}.json", &day[..10]),
                    mime: "application/json",
                    bytes: std::rc::Rc::new(store.export(now).into_bytes()),
                });
                self.note = "Saved your records as a file.".into();
                self.announce(self.note.clone());
            }
            ShellMsg::Import(text) => match store.import(&text) {
                Ok(_) => {
                    did.reload = true;
                    did.effects.push(Effect::Tell);
                }
                Err(f) => {
                    self.note = f.message;
                    self.announce(self.note.clone());
                }
            },
            ShellMsg::Erase => {
                if self.sure {
                    did.erase = true;
                } else {
                    self.sure = true;
                    self.announce("Press again to erase your progress in this applet.".into());
                }
            }
            ShellMsg::Card(t) => {
                self.back = (!t.id.is_empty()).then(|| t.id.clone());
                did.card = Some(CardEvent::Opened(t.w.clone()));
                self.open = Open::Card(t);
                did.effects.push(focus("ts-card"));
            }
            ShellMsg::CardSay => {
                if let (Open::Card(t), Some(env)) = (&self.open, env) {
                    let clip = match env.word(&t.w) {
                        Some(w) if t.zy.is_none() => env.clip_word(w),
                        _ => env.clip(&[tok_of(t)]),
                    };
                    did.effects.push(Effect::Play { what: Play::one(clip), on: std::rc::Rc::new(|_| None) });
                }
            }
            ShellMsg::CardStatus(s) => {
                if let Open::Card(t) = &self.open {
                    store.set_word(&t.w, |n| n.status = Some(s));
                    did.card = Some(CardEvent::Status(t.w.clone(), s));
                    did.effects.push(Effect::Tell);
                }
            }
            ShellMsg::CardRuby(r) => {
                if let Open::Card(t) = &self.open {
                    store.set_word(&t.w, |n| n.ruby = r);
                    did.card = Some(CardEvent::Reading(t.w.clone(), r.unwrap_or_default()));
                }
            }
            ShellMsg::Pick(p) => {
                self.announce("Picked up. Choose where to put it, or press Escape.".into());
                did.effects.push(Effect::Sfx(Sfx::Pick));
                self.picked = Some(p);
            }
            ShellMsg::Unpick => self.picked = None,
            ShellMsg::Retry => did.reload = true,
        }
        did
    }

    fn close<M>(&mut self, did: &mut Did<M>) {
        if matches!(self.open, Open::Card(_)) {
            did.card = Some(CardEvent::Closed);
        }
        if self.open != Open::Nothing
            && let Some(id) = self.back.take()
        {
            did.effects.push(Effect::Focus(id));
        }
        self.open = Open::Nothing;
    }

    pub(crate) fn view<M: Clone + 'static>(
        &self,
        meta: &Meta,
        env: Option<&Env>,
        store: Option<&Store>,
        body: Node<Root<M>>,
        width: f32,
    ) -> Node<Root<M>> {
        let sh = |n: Node<ShellMsg>| n.map(Root::Shell);
        div()
            .class("app")
            .kid(sh(header().class("bar").kids([
                h1(meta.title).class("title"),
                div().class("tools").kids([
                    button()
                        .id("ts-help")
                        .class("tool")
                        .aria("How to play")
                        .attr("aria-expanded", if self.open == Open::Help { "true" } else { "false" })
                        .kid(icon("help"))
                        .on_click(ShellMsg::Help),
                    button()
                        .id("ts-settings")
                        .class("tool")
                        .aria("Settings")
                        .attr("aria-expanded", if self.open == Open::Settings { "true" } else { "false" })
                        .kid(icon("settings"))
                        .on_click(ShellMsg::Settings),
                ]),
            ])))
            .kid(main().class("stage").id("ts-stage").attr("tabindex", "-1").kid(body))
            .kid(match (&self.open, env, store) {
                (Open::Help, ..) => sh(help(meta)),
                (Open::Settings, ..) => sh(self.settings(store)),
                (Open::Card(t), Some(env), Some(store)) => sh(self.card(t, env, &store.word(&t.w), width)),
                _ => empty(),
            })
            .kid(div().class("sr").role("status").attr("aria-live", "polite").id("ts-live").text(format!(
                "{}{}",
                self.said.0,
                if self.said.1 % 2 == 1 { "\u{a0}" } else { "" }
            )))
    }

    fn settings(&self, store: Option<&Store>) -> Node<ShellMsg> {
        let ruby = self.ruby();
        let theme = self.theme();
        panel("Settings").kids([
            choice(
                "Reading beside characters",
                [("Zhuyin", Ruby::Zhuyin), ("Pinyin", Ruby::Pinyin), ("None", Ruby::None)].map(|(l, r)| (l, r == ruby, ShellMsg::Ruby(r))),
            ),
            choice(
                "Colours",
                [("As on this device", Theme::Auto), ("Light", Theme::Light), ("Dark", Theme::Dark)]
                    .map(|(l, t)| (l, t == theme, ShellMsg::Theme(t))),
            ),
            choice("Sound effects", [("On", true), ("Off", false)].map(|(l, v)| (l, v == self.prefs.sound, ShellMsg::Sound(v)))),
            div().class("set").kids([
                h3("Your records"),
                p(if store.is_none_or(Store::lasting) {
                    "Your progress in all applets is kept in this browser only."
                } else {
                    "This browser does not keep records for this page. Save them as a file before you leave."
                }),
                div().class("row").kids([
                    btn("Save as a file").class("quiet").on_click(ShellMsg::Export),
                    label().class("quiet file").text("Load a file").kid(
                        el("input")
                            .attr("type", "file")
                            .attr("accept", ".json,application/json")
                            .aria("Load a records file")
                            .on(On::Change, |e| Some(ShellMsg::Import(e.value.clone()))),
                    ),
                    btn(if self.sure { "Press again to erase" } else { "Erase this applet's progress" })
                        .class("quiet")
                        .class_if(self.sure, "danger")
                        .on_click(ShellMsg::Erase),
                ]),
                when(!self.note.is_empty(), || p(self.note.clone()).class("note")),
            ]),
        ])
    }

    fn card(&self, t: &WordTap, env: &Env, note: &WordNote, width: f32) -> Node<ShellMsg> {
        let tok = tok_of(t);
        let syl = env.lex.syllables(&tok);
        let entry = env.lex.get(&t.w);
        let gloss = env.gloss(&tok);
        let mine = env.word(&t.w);
        let mw: Vec<String> =
            mine.map(|w| w.mw.clone()).filter(|m| !m.is_empty()).or_else(|| entry.map(|e| e.mw.clone())).unwrap_or_default();
        let show = if self.ruby() == Ruby::Pinyin { Ruby::Pinyin } else { Ruby::Zhuyin };
        let status = note.status.unwrap_or(Status::New);
        let room = if t.room.0 > 0.0 { t.room.0 } else { width };
        let wide = (room - 16.0).clamp(240.0, 320.0);
        let left = (t.rect.x + t.rect.w / 2.0 - wide / 2.0).clamp(8.0, (room - wide - 8.0).max(8.0));
        let above = t.rect.y > 300.0 && t.room.1 - (t.rect.y + t.rect.h) < 300.0;
        let place = if above {
            format!("left:{left:.0}px;width:{wide:.0}px;bottom:{:.0}px", t.room.1 - t.rect.y + 8.0)
        } else {
            format!("left:{left:.0}px;width:{wide:.0}px;top:{:.0}px", t.rect.y + t.rect.h + 8.0)
        };
        div()
            .class("card-pop")
            .id("ts-card")
            .style(place)
            .role("dialog")
            .attr("data-layer", "card")
            .attr("tabindex", "-1")
            .aria(format!("Dictionary: {}", t.w))
            .kids([
                div().class("card-top").kids([
                    // Small enough that a long word stays on one line beside the two buttons.
                    zh::cells(&t.w, &syl, show).style(format!(
                        "--cell:{:.0}px",
                        ((wide - 124.0) / (t.w.chars().count() as f32 * if show == Ruby::Zhuyin { 1.46 } else { 1.0 })).clamp(30.0, 54.0)
                    )),
                    div().class("tools").kids([
                        button().class("tool").aria(format!("Hear {}", t.w)).hotkey("h").kid(icon("sound")).on_click(ShellMsg::CardSay),
                        button().class("tool").aria("Close").kid(icon("close")).on_click(ShellMsg::Close),
                    ]),
                ]),
                p(if gloss.is_empty() { "This word is not in the dictionary of this applet.".to_string() } else { gloss }).class("gloss"),
                p(syl.iter().map(|s| if show == Ruby::Pinyin { s.zhuyin() } else { s.pinyin() }).collect::<Vec<_>>().join(" "))
                    .class("other"),
                when(!mw.is_empty(), || p("Measure word: ").kid(span().zh().text(mw.join("、")))),
                match (&note.keyword, &note.mnemonic) {
                    (None, None) => empty(),
                    (k, m) => div().class("mine").kids([
                        h3("Your memory aid"),
                        k.as_ref().map_or_else(empty, |k| p(k.clone()).class("keyword")),
                        m.as_ref().map_or_else(empty, |m| p(m.clone())),
                    ]),
                },
                choice(
                    "This word is",
                    [("New", Status::New), ("Learning", Status::Learning), ("Known", Status::Known)]
                        .map(|(l, s)| (l, s == status, ShellMsg::CardStatus(s))),
                ),
                choice(
                    "Reading beside this word",
                    [("Zhuyin", Ruby::Zhuyin), ("Pinyin", Ruby::Pinyin), ("None", Ruby::None)]
                        .map(|(l, r)| (l, note.ruby.unwrap_or_else(|| self.ruby()) == r, ShellMsg::CardRuby(Some(r)))),
                ),
                mine.and_then(|w| w.lesson).map_or_else(empty, |l| p(Vx::citation(l)).class("cite")),
            ])
    }
}

fn tok_of(t: &WordTap) -> Tok {
    Tok { w: t.w.clone(), en: t.en.clone(), zy: t.zy.clone(), py: t.py.clone(), ..Tok::default() }
}

fn panel(title: &'static str) -> Node<ShellMsg> {
    div()
        .class("panel")
        .id("ts-panel")
        .role("dialog")
        .attr("data-layer", "panel")
        .attr("tabindex", "-1")
        .aria(title)
        .kid(div().class("panel-top").kids([h2(title), button().class("tool").aria("Close").kid(icon("close")).on_click(ShellMsg::Close)]))
}

fn help(meta: &Meta) -> Node<ShellMsg> {
    panel("How to play").kids([
        p(meta.how),
        when(!meta.note.is_empty(), || p(meta.note).class("note")),
        h3("Keys"),
        ul().class("keys").kids([
            li().text("Tab moves between controls, and Enter or Space presses one."),
            li().text("Number keys choose an option."),
            li().text("Space picks up a tile. Tab to a place, or to the tile it should stand before, and press Enter to put it down."),
            li().text("In a sentence, the arrow keys move from word to word, and Enter opens the dictionary."),
            li().text("Escape closes a card or puts a tile back."),
        ]),
    ])
}

/// A row of buttons of which one is on.
fn choice<const N: usize>(title: &'static str, of: [(&'static str, bool, ShellMsg); N]) -> Node<ShellMsg> {
    div().class("set").kids([
        h3(title),
        div().class("seg").role("group").aria(title).kids(of.into_iter().map(|(l, on, m)| btn(l).pressed(on).on_click(m))),
    ])
}

/// Small line drawings for controls. They are decoration: the button carries the name.
pub fn icon<M>(name: &str) -> Node<M> {
    let d: &'static str = match name {
        "help" => "M9 9a3 3 0 1 1 4.2 2.7c-.8.4-1.2 1-1.2 1.8v.5M12 17.5v.1",
        "settings" => "M4 7h9M17 7h3M4 17h3M11 17h9M15 4.5v5M9 14.5v5",
        "close" => "M6 6l12 12M18 6L6 18",
        "sound" => "M4 9.5v5h3.5L12 18.5v-13L7.5 9.5H4zM15.5 9a4.5 4.5 0 0 1 0 6M18 6.5a8 8 0 0 1 0 11",
        "mic" => "M12 3.5a2.5 2.5 0 0 0-2.5 2.5v5.5a2.5 2.5 0 0 0 5 0V6A2.5 2.5 0 0 0 12 3.5zM6.5 11a5.5 5.5 0 0 0 11 0M12 16.5V20M9 20h6",
        "stop" => "M7 7h10v10H7z",
        "play" => "M8 5.5v13l10.5-6.5z",
        "pause" => "M8.5 6v12M15.5 6v12",
        "undo" => "M9 6L5 10l4 4M5 10h9a5 5 0 0 1 0 10h-3",
        "bin" => "M5 7h14M10 7V5h4v2M7 7l1 12.5h8L17 7M10.5 10.5v6M13.5 10.5v6",
        "check" => "M5 12.5l4.5 4.5L19 7.5",
        "cross" => "M7 7l10 10M17 7L7 17",
        "next" => "M9 5.5l6.5 6.5L9 18.5",
        "back" => "M15 5.5L8.5 12l6.5 6.5",
        "up" => "M6 15l6-6 6 6",
        "down" => "M6 9l6 6 6-6",
        "lock" => "M7 11V8a5 5 0 0 1 10 0v3M6 11h12v8.5H6z",
        "camera" => "M4 8h3.5L9 5.5h6L16.5 8H20v11H4zM12 16.5a3.2 3.2 0 1 0 0-6.4 3.2 3.2 0 0 0 0 6.4z",
        "print" => "M7 9V4h10v5M7 17H4.5V9h15v8H17M7 14h10v6H7z",
        "flag" => "M6 20V5h11l-2 3.5L17 12H6",
        "star" => "M12 4l2.4 5 5.6.8-4 3.9.9 5.5-4.9-2.6-4.9 2.6.9-5.5-4-3.9 5.6-.8z",
        "clock" => "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16zM12 7.5V12l3 2",
        _ => "",
    };
    svg(24.0, 24.0).class("icon").hidden_from_readers().kid(sv("path").attr("d", d))
}

pub(crate) fn error_view(f: &Fault) -> Node<ShellMsg> {
    let (title, help) = match f.code {
        ErrorCode::MissingPack => (
            "The exercises could not be loaded",
            "Check your connection, then try again. If this page is part of another site, its owner may need to fix the data.",
        ),
        ErrorCode::BadConfig => ("This applet was set up wrongly", "The page that shows this applet gave it settings it cannot use."),
        ErrorCode::Unsupported => ("This browser cannot run this applet", "Try a current version of Chrome, Edge, Firefox or Safari."),
        ErrorCode::PermissionDenied => ("Permission is needed", "Allow access in the browser's site settings, then try again."),
        ErrorCode::NetworkNeeded => ("This needs a connection", "Connect to the internet, then try again."),
    };
    div().class("fault").role("alert").kids([
        h2(title),
        p(f.message.clone()).class("why"),
        p(help),
        btn("Try again").class("go").focus_here().on_click(ShellMsg::Retry),
    ])
}

pub(crate) fn loading_view() -> Node<ShellMsg> {
    div().class("loading").role("status").kids([
        span().class("cells").hidden_from_readers().kids((0..3).map(|_| span().class("cellbox").kid(span().class("cell")))),
        p("Loading"),
    ])
}
