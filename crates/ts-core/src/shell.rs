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

    Escape,
    Ruby(Ruby),
    Theme(Theme),
    Look(Option<Ruby>, Option<Theme>),
    Sound(bool),
    Export,

    Import(String),

    Erase,
    Card(WordTap),
    CardSay,
    CardStatus(Status),

    CardRuby(Option<Ruby>),
    Pick(String),
    Unpick,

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

    ruby: Option<Ruby>,
    theme: Option<Theme>,
    bare: bool,
    pub picked: Option<String>,
    open: Open,

    back: Option<String>,
    sure: bool,
    note: String,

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
        *self = Shell { prefs: store.prefs(), ruby: config.ruby, theme: config.theme, bare: config.bare, ..Shell::default() };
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

    pub fn said(&self) -> &str {
        &self.said.0
    }

    pub fn is_calm(&self) -> bool {
        self.open == Open::Nothing && self.picked.is_none()
    }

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
            ShellMsg::Look(ruby, theme) => {
                self.ruby = ruby.or(self.ruby);
                self.theme = theme.or(self.theme);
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
                self.note = "Your progress is saved as a file.".into();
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
                self.back = Some(t.id.clone());
                did.card = Some(CardEvent::Opened(t.w.clone()));
                did.effects.push(Effect::Preload(env.and_then(|e| e.clip(&[tok_of(&t)])).into_iter().collect()));
                self.open = Open::Card(t);
                did.effects.push(focus("ts-card"));
            }
            ShellMsg::CardSay => {
                if let (Open::Card(t), Some(env)) = (&self.open, env)
                    && let Some(clip) = env.clip(&[tok_of(t)])
                {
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
                if self.prefs.sound {
                    did.effects.push(Effect::Sfx(Sfx::Pick));
                }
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
            .class_if(self.bare, "bare")
            .kid(when(!self.bare, || {
                sh(header().class("bar").kids([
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
                ]))
            }))
            .kid(main().class("stage").id("ts-stage").attr("tabindex", "-1").kid(body))
            .kid(match (&self.open, env, store) {
                (Open::Help, ..) => sh(help(meta, self.bare.then(|| self.ruby()))),
                (Open::Settings, ..) => sh(self.settings(store)),
                (Open::Card(t), Some(env), Some(store)) => sh(self.card(t, env, &store.word(&t.w), width)),
                _ => empty(),
            })
            .kid(
                div()
                    .class("sr")
                    .role("status")
                    .attr("aria-live", "polite")
                    .id("ts-live")
                    .kid(zh::mixed(&self.said.0))
                    .text(if self.said.1 % 2 == 1 { "\u{a0}" } else { "" }),
            )
    }

    fn settings(&self, store: Option<&Store>) -> Node<ShellMsg> {
        let ruby = self.ruby();
        let theme = self.theme();
        panel("Settings").kids([
            above_the_words(ruby),
            choice(
                "Look",
                [("Light", Theme::Light), ("Charcoal", Theme::Dark), ("Match my device", Theme::Auto)]
                    .map(|(l, t)| (l, t == theme, ShellMsg::Theme(t))),
            ),
            choice("Sounds when you answer", [("On", true), ("Off", false)].map(|(l, v)| (l, v == self.prefs.sound, ShellMsg::Sound(v)))),
            div().class("set").kids([
                h3("Your progress"),
                p(if store.is_none_or(Store::lasting) {
                    "What you practiced is kept in this browser only."
                } else {
                    "This browser does not keep your progress for this page. Save it as a file before you leave."
                }),
                div().class("row").kids([
                    btn("Save as a file").class("quiet").on_click(ShellMsg::Export),
                    label().class("quiet file").text("Load a file").kid(
                        el("input")
                            .attr("type", "file")
                            .attr("accept", ".json,application/json")
                            .aria("Load a progress file")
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
        let syl = crate::zh::as_said(&t.w, &env.lex.syllables(&tok));
        let entry = env.lex.get(&t.w);
        let gloss = env.gloss(&tok);
        let mine = env.word(&t.w);
        let mw: Vec<String> =
            mine.map(|w| w.mw.clone()).filter(|m| !m.is_empty()).or_else(|| entry.map(|e| e.mw.clone())).unwrap_or_default();
        let show = if self.ruby() == Ruby::Zhuyin { Ruby::Zhuyin } else { Ruby::Pinyin };
        let status = note.status.unwrap_or(Status::New);
        let room = if t.room.0 > 0.0 { t.room.0 } else { width };
        let wide = (room - 16.0).clamp(240.0, 320.0);
        let left = (t.rect.x + t.rect.w / 2.0 - wide / 2.0).clamp(8.0, (room - wide - 8.0).max(8.0));
        let above = t.rect.y > 300.0 && t.room.1 - (t.rect.y + t.rect.h) < 300.0;
        let place = if above {
            let most = (t.rect.y - 16.0).min(480.0);
            format!("left:{left:.0}px;width:{wide:.0}px;bottom:{:.0}px;max-height:{most:.0}px", t.room.1 - t.rect.y + 8.0)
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
                    zh::cells(&t.w, &syl, show).style(format!(
                        "--cell:{:.0}px",
                        ((wide - 124.0) / (t.w.chars().count() as f32 * if show == Ruby::Zhuyin { 1.46 } else { 1.0 })).clamp(30.0, 54.0)
                    )),
                    div().class("tools").kids([
                        when(mine.is_some_and(|w| !w.audio.is_empty()), || {
                            button().class("tool").aria(format!("Hear {}", t.w)).hotkey("h").kid(icon("sound")).on_click(ShellMsg::CardSay)
                        }),
                        button().class("tool").aria("Close").kid(icon("close")).on_click(ShellMsg::Close),
                    ]),
                ]),
                p("").class("gloss").kid(crate::zh::mixed(if gloss.is_empty() {
                    "This word is not in the dictionary of this applet."
                } else {
                    &gloss
                })),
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
                    "Above this word",
                    RUBY.map(|(l, r)| (l, note.ruby.unwrap_or_else(|| self.ruby()) == r, ShellMsg::CardRuby(Some(r)))),
                ),
            ])
    }
}

const RUBY: [(&str, Ruby); 3] = [("Pinyin", Ruby::Pinyin), ("Zhuyin", Ruby::Zhuyin), ("Off", Ruby::None)];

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

fn help(meta: &Meta, ruby: Option<Ruby>) -> Node<ShellMsg> {
    let line = |s: &'static str| li().text(s);
    let for_what = |k: &Keys| {
        line(match k {
            Keys::Numbers => "Number keys choose an option.",
            Keys::Tiles => "Space picks up a tile. Tab to a place, or to the tile it should stand before, and press Enter to put it down.",
            Keys::Pen => {
                "In the square to write in, the arrow keys move the pen, Space sets a point, Enter ends the stroke, and Escape drops it."
            }
        })
    };
    panel("How to play")
        .kids([p(meta.how), when(!meta.note.is_empty(), || p(meta.note).class("note"))])
        .kid(ruby.map_or_else(empty, above_the_words))
        .kid(
            div().class("for-keys").kid(h3("Keys")).kid(
                ul().class("keys")
                    .kid(line("Tab moves between controls, and Enter or Space presses one."))
                    .kids(meta.keys.iter().map(for_what))
                    .kid(line("In a line of Chinese, the arrow keys move from word to word, and Enter opens the dictionary."))
                    .kid(line("Escape closes a card or puts a tile back.")),
            ),
        )
}

fn above_the_words(ruby: Ruby) -> Node<ShellMsg> {
    choice("Above the words", RUBY.map(|(l, r)| (l, r == ruby, ShellMsg::Ruby(r))))
}

fn choice<const N: usize>(title: &'static str, of: [(&'static str, bool, ShellMsg); N]) -> Node<ShellMsg> {
    div().class("set").kids([
        h3(title),
        div().class("seg").role("group").aria(title).kids(of.into_iter().map(|(l, on, m)| btn(l).pressed(on).on_click(m))),
    ])
}

#[inline(never)]
fn outline(name: &str) -> &'static str {
    match name {
        "help" => "M2 12a10 10 0 1 0 20 0a10 10 0 1 0 -20 0M9 9.5a3 2.5 0 0 1 6 0c0 2-2 2-3 3.5M12 17h.01",
        "settings" => {
            "M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 2.34 2.34 0 0 1 2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 2.34 2.34 0 0 0-3.319 1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 2.34 2.34 0 0 1-2.33-4.033 2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319-1.915M9 12a3 3 0 1 0 6 0a3 3 0 1 0 -6 0"
        }
        "close" => "M18 6 6 18M0 0m6 6 12 12",
        "sound" => {
            "M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298zM16 9a5 5 0 0 1 0 6M19.364 18.364a9 9 0 0 0 0-12.728"
        }
        "mic" => "M12 19v3M19 10v2a7 7 0 0 1-14 0v-2M12 2h0a3 3 0 0 1 3 3v7a3 3 0 0 1 -3 3h-0a3 3 0 0 1 -3 -3v-7a3 3 0 0 1 3 -3z",
        "stop" => "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1 -2 2h-14a2 2 0 0 1 -2 -2v-14a2 2 0 0 1 2 -2z",
        "play" => "M5 5a2 2 0 0 1 3.008-1.728l11.997 6.998a2 2 0 0 1 .003 3.458l-12 7A2 2 0 0 1 5 19z",
        "pause" => {
            "M15 3h3a1 1 0 0 1 1 1v16a1 1 0 0 1 -1 1h-3a1 1 0 0 1 -1 -1v-16a1 1 0 0 1 1 -1zM6 3h3a1 1 0 0 1 1 1v16a1 1 0 0 1 -1 1h-3a1 1 0 0 1 -1 -1v-16a1 1 0 0 1 1 -1z"
        }
        "undo" => "M9 14 4 9l5-5M4 9h10.5a5.5 5.5 0 0 1 5.5 5.5 5.5 5.5 0 0 1-5.5 5.5H11",
        "bin" => "M10 11v6M14 11v6M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6M3 6h18M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2",
        "check" => "M20 6 9 17l-5-5",
        "cross" => "M18 6 6 18M0 0m6 6 12 12",
        "next" => "m9 18 6-6-6-6",
        "back" => "m15 18-6-6 6-6",
        "up" => "m18 15-6-6-6 6",
        "down" => "m6 9 6 6 6-6",
        "lock" => "M5 11h14a2 2 0 0 1 2 2v7a2 2 0 0 1 -2 2h-14a2 2 0 0 1 -2 -2v-7a2 2 0 0 1 2 -2zM7 11V7a5 5 0 0 1 10 0v4",
        "camera" => {
            "M13.997 4a2 2 0 0 1 1.76 1.05l.486.9A2 2 0 0 0 18.003 7H20a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V9a2 2 0 0 1 2-2h1.997a2 2 0 0 0 1.759-1.048l.489-.904A2 2 0 0 1 10.004 4zM9 13a3 3 0 1 0 6 0a3 3 0 1 0 -6 0"
        }
        "print" => {
            "M6 18H4a2 2 0 0 1-2-2v-5a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2v5a2 2 0 0 1-2 2h-2M6 9V3a1 1 0 0 1 1-1h10a1 1 0 0 1 1 1v6M7 14h10a1 1 0 0 1 1 1v6a1 1 0 0 1 -1 1h-10a1 1 0 0 1 -1 -1v-6a1 1 0 0 1 1 -1z"
        }
        "flag" => {
            "M4 22V4a1 1 0 0 1 .4-.8A6 6 0 0 1 8 2c3 0 5 2 7.333 2q2 0 3.067-.8A1 1 0 0 1 20 4v10a1 1 0 0 1-.4.8A6 6 0 0 1 16 16c-3 0-5-2-8-2a6 6 0 0 0-4 1.528"
        }
        "star" => {
            "M11.525 2.295a.53.53 0 0 1 .95 0l2.31 4.679a2.12 2.12 0 0 0 1.595 1.16l5.166.756a.53.53 0 0 1 .294.904l-3.736 3.638a2.12 2.12 0 0 0-.611 1.878l.882 5.14a.53.53 0 0 1-.771.56l-4.618-2.428a2.12 2.12 0 0 0-1.973 0L6.396 21.01a.53.53 0 0 1-.77-.56l.881-5.139a2.12 2.12 0 0 0-.611-1.879L2.16 9.795a.53.53 0 0 1 .294-.906l5.165-.755a2.12 2.12 0 0 0 1.597-1.16z"
        }
        "clock" => "M2 12a10 10 0 1 0 20 0a10 10 0 1 0 -20 0M12 6v6l4 2",
        "headphones" => {
            "M3 14h3a2 2 0 0 1 2 2v3a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-7a9 9 0 0 1 18 0v7a2 2 0 0 1-2 2h-1a2 2 0 0 1-2-2v-3a2 2 0 0 1 2-2h3"
        }
        "tones" => "M2 10v3M6 6v11M10 3v18M14 8v7M18 5v13M22 10v3",
        "pairs" => {
            "M15.39 4.39a1 1 0 0 0 1.68-.474 2.5 2.5 0 1 1 3.014 3.015 1 1 0 0 0-.474 1.68l1.683 1.682a2.414 2.414 0 0 1 0 3.414L19.61 15.39a1 1 0 0 1-1.68-.474 2.5 2.5 0 1 0-3.014 3.015 1 1 0 0 1 .474 1.68l-1.683 1.682a2.414 2.414 0 0 1-3.414 0L8.61 19.61a1 1 0 0 0-1.68.474 2.5 2.5 0 1 1-3.014-3.015 1 1 0 0 0 .474-1.68l-1.683-1.682a2.414 2.414 0 0 1 0-3.414L4.39 8.61a1 1 0 0 1 1.68.474 2.5 2.5 0 1 0 3.014-3.015 1 1 0 0 1-.474-1.68l1.683-1.682a2.414 2.414 0 0 1 3.414 0z"
        }
        "keyboard" => {
            "M10 8h.01M12 12h.01M14 8h.01M16 12h.01M18 8h.01M6 8h.01M7 16h10M8 12h.01M4 4h16a2 2 0 0 1 2 2v12a2 2 0 0 1 -2 2h-16a2 2 0 0 1 -2 -2v-12a2 2 0 0 1 2 -2z"
        }
        "gap" => {
            "M12 20h-1a2 2 0 0 1-2-2 2 2 0 0 1-2 2H6M13 8h7a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2h-7M5 16H4a2 2 0 0 1-2-2v-4a2 2 0 0 1 2-2h1M6 4h1a2 2 0 0 1 2 2 2 2 0 0 1 2-2h1M9 6v12"
        }
        "shapes" => {
            "M8.3 10a.7.7 0 0 1-.626-1.079L11.4 3a.7.7 0 0 1 1.198-.043L16.3 8.9a.7.7 0 0 1-.572 1.1ZM4 14h5a1 1 0 0 1 1 1v5a1 1 0 0 1 -1 1h-5a1 1 0 0 1 -1 -1v-5a1 1 0 0 1 1 -1zM14 17.5a3.5 3.5 0 1 0 7 0a3.5 3.5 0 1 0 -7 0"
        }
        "ear" => "M6 8.5a6.5 6.5 0 1 1 13 0c0 6-6 6-6 10a3.5 3.5 0 1 1-7 0M15 8.5a2.5 2.5 0 0 0-5 0v1a2 2 0 1 1 0 4",
        "dictation" => {
            "M13.4 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-7.4M2 6h4M2 10h4M2 14h4M2 18h4M21.378 5.626a1 1 0 1 0-3.004-3.004l-5.01 5.012a2 2 0 0 0-.506.854l-.837 2.87a.5.5 0 0 0 .62.62l2.87-.837a2 2 0 0 0 .854-.506z"
        }
        "change" => {
            "M14 4a1 1 0 0 1 1-1M15 10a1 1 0 0 1-1-1M21 4a1 1 0 0 0-1-1M21 9a1 1 0 0 1-1 1M3 7l3 3 3-3M6 10V5a2 2 0 0 1 2-2h2M4 14h5a1 1 0 0 1 1 1v5a1 1 0 0 1 -1 1h-5a1 1 0 0 1 -1 -1v-5a1 1 0 0 1 1 -1z"
        }
        "ending" => {
            "M15.39 4.39a1 1 0 0 0 1.68-.474 2.5 2.5 0 1 1 3.014 3.015 1 1 0 0 0-.474 1.68l1.683 1.682a2.414 2.414 0 0 1 0 3.414L19.61 15.39a1 1 0 0 1-1.68-.474 2.5 2.5 0 1 0-3.014 3.015 1 1 0 0 1 .474 1.68l-1.683 1.682a2.414 2.414 0 0 1-3.414 0L8.61 19.61a1 1 0 0 0-1.68.474 2.5 2.5 0 1 1-3.014-3.015 1 1 0 0 0 .474-1.68l-1.683-1.682a2.414 2.414 0 0 1 0-3.414L4.39 8.61a1 1 0 0 1 1.68.474 2.5 2.5 0 1 0 3.014-3.015 1 1 0 0 1-.474-1.68l1.683-1.682a2.414 2.414 0 0 1 3.414 0z"
        }
        "swap" => "M8 3 4 7l4 4M4 7h16M16 21l4-4-4-4M20 17H4",
        "text" => {
            "M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2zM14 2v5a1 1 0 0 0 1 1h5M10 9H8M16 13H8M16 17H8"
        }
        "steps" => "M13 5h8M13 12h8M13 19h8M3 17l2 2 4-4M3 7l2 2 4-4",
        "lanes" => "M5 3v14M12 3v8M19 3v18",
        "judge" => "M12 3v18M19 8l3 8a5 5 0 0 1-6 0zV7M3 7h1a17 17 0 0 0 8-2 17 17 0 0 0 8 2h1M5 8l3 8a5 5 0 0 1-6 0zV7M7 21h10",
        "find" => "M8 11l2 2 4-4M3 11a8 8 0 1 0 16 0a8 8 0 1 0 -16 0M21 21l-4.3-4.3",
        "longer" => "M21 12H3M7 8l-4 4 4 4M17 8l4 4-4 4",
        "insert" => {
            "M9 3h11a1 1 0 0 1 1 1v5a1 1 0 0 1 -1 1h-11a1 1 0 0 1 -1 -1v-5a1 1 0 0 1 1 -1zM2 9l3 3-3 3M9 14h11a1 1 0 0 1 1 1v5a1 1 0 0 1 -1 1h-11a1 1 0 0 1 -1 -1v-5a1 1 0 0 1 1 -1z"
        }
        "blocks" => {
            "M10 22V7a1 1 0 0 0-1-1H4a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-5a1 1 0 0 0-1-1H2M15 2h6a1 1 0 0 1 1 1v6a1 1 0 0 1 -1 1h-6a1 1 0 0 1 -1 -1v-6a1 1 0 0 1 1 -1z"
        }
        "order" => "M8 3 4 7l4 4M4 7h16M0 0m16 21 4-4-4-4M20 17H4",
        "pencil" => {
            "M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497zM0 0m15 5 4 4"
        }
        "pen" => {
            "M13 21h8M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z"
        }
        "cards" => {
            "M12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83zM2 12a1 1 0 0 0 .58.91l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9A1 1 0 0 0 22 12M2 17a1 1 0 0 0 .58.91l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9A1 1 0 0 0 22 17"
        }
        "blank" => {
            "M12 20h-1a2 2 0 0 1-2-2 2 2 0 0 1-2 2H6M13 8h7a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2h-7M5 16H4a2 2 0 0 1-2-2v-4a2 2 0 0 1 2-2h1M6 4h1a2 2 0 0 1 2 2 2 2 0 0 1 2-2h1M9 6v12"
        }
        "link" => "M17 5a2 2 0 1 0 4 0a2 2 0 1 0 -4 0M3 19a2 2 0 1 0 4 0a2 2 0 1 0 -4 0M5 17A12 12 0 0 1 17 5",
        "chat" => {
            "M2.992 16.342a2 2 0 0 1 .094 1.167l-1.065 3.29a1 1 0 0 0 1.236 1.168l3.413-.998a2 2 0 0 1 1.099.092 10 10 0 1 0-4.777-4.719"
        }
        "book" => {
            "M12 5v16M20.001 19A2 2 0 0 0 22 17V5a2 2 0 0 0-1.999-2L16 3.002A5 5 0 0 0 12 5a5 5 0 0 0-4-2H4a2 2 0 0 0-2 2v12a2 2 0 0 0 1.999 2H8a5 5 0 0 1 4 2 5 5 0 0 1 4-2z"
        }
        "eye" => {
            "M2.062 12.348a1 1 0 0 1 0-.696 10.75 10.75 0 0 1 19.876 0 1 1 0 0 1 0 .696 10.75 10.75 0 0 1-19.876 0M9 12a3 3 0 1 0 6 0a3 3 0 1 0 -6 0"
        }
        "delete" => {
            "M10 5a2 2 0 0 0-1.344.519l-6.328 5.74a1 1 0 0 0 0 1.481l6.328 5.741A2 2 0 0 0 10 19h10a2 2 0 0 0 2-2V7a2 2 0 0 0-2-2zM0 0m12 9 6 6M0 0m18 9-6 6"
        }
        "grip" => {
            "M11 9a1 1 0 1 0 2 0a1 1 0 1 0 -2 0M18 9a1 1 0 1 0 2 0a1 1 0 1 0 -2 0M4 9a1 1 0 1 0 2 0a1 1 0 1 0 -2 0M11 15a1 1 0 1 0 2 0a1 1 0 1 0 -2 0M18 15a1 1 0 1 0 2 0a1 1 0 1 0 -2 0M4 15a1 1 0 1 0 2 0a1 1 0 1 0 -2 0"
        }
        "sort" => {
            "M12 3v8M8 7l4 4 4-4M4 15h4a1 1 0 0 1 1 1v4a1 1 0 0 1 -1 1h-4a1 1 0 0 1 -1 -1v-4a1 1 0 0 1 1 -1zM16 15h4a1 1 0 0 1 1 1v4a1 1 0 0 1 -1 1h-4a1 1 0 0 1 -1 -1v-4a1 1 0 0 1 1 -1z"
        }
        "layout" => {
            "M4 3h5a1 1 0 0 1 1 1v16a1 1 0 0 1 -1 1h-5a1 1 0 0 1 -1 -1v-16a1 1 0 0 1 1 -1zM15 3h5a1 1 0 0 1 1 1v5a1 1 0 0 1 -1 1h-5a1 1 0 0 1 -1 -1v-5a1 1 0 0 1 1 -1zM15 14h5a1 1 0 0 1 1 1v5a1 1 0 0 1 -1 1h-5a1 1 0 0 1 -1 -1v-5a1 1 0 0 1 1 -1z"
        }
        "again" => "M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8M3 3v5h5",
        "right" => "M2 12a10 10 0 1 0 20 0a10 10 0 1 0 -20 0M0 0m16 9-5.5 5.5L8 12",
        _ => "",
    }
}

pub fn icon<M>(name: &str) -> Node<M> {
    svg(24.0, 24.0).class("icon").hidden_from_readers().kid(sv("path").attr("d", outline(name)))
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
        when(f.code != ErrorCode::BadConfig, || btn("Try again").class("go").focus_here().on_click(ShellMsg::Retry)),
    ])
}

pub(crate) fn loading_view() -> Node<ShellMsg> {
    div().class("loading").role("status").kid(p("Loading"))
}
