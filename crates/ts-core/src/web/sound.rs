use super::js;
use crate::app::{Play, Recording, Sfx, Sound};
use js_sys::{Array, ArrayBuffer, Float32Array, Promise};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, future_to_promise, spawn_local};
use web_sys as w;

const RATE: f32 = 48_000.0;
const SFX_RATE: f32 = 24_000.0;
const KEEP: usize = 96;
const EFFECTS: [Sfx; 8] = [Sfx::Right, Sfx::Wrong, Sfx::Tap, Sfx::Pick, Sfx::Drop, Sfx::Tick, Sfx::Finish, Sfx::Level];

thread_local! {
    static SYSTEM: RefCell<Option<w::AudioContext>> = const { RefCell::new(None) };
    static SHORT: RefCell<HashMap<String, w::AudioBuffer>> = RefCell::default();
    static SPEAKERS: Cell<u32> = const { Cell::new(0) };
}

pub fn session(kind: &str) {
    let session = js::get(&js::win().navigator(), "audioSession");
    if session.is_object() {
        js::set(&session, "type", &kind.into());
    }
}

fn system() -> Option<w::AudioContext> {
    let closed = |c: &w::AudioContext| c.state() == w::AudioContextState::Closed;
    if let Some(c) = SYSTEM.with_borrow(|c| c.clone()).filter(|c| !closed(c)) {
        return Some(c);
    }
    let mut made = None;
    js::measured("tsumugu:open-sound", || {
        session("playback");
        made = w::AudioContext::new().ok();
    });
    SYSTEM.set(made.clone());
    made
}

pub fn is_open() -> bool {
    SYSTEM.with_borrow(Option::is_some)
}

#[derive(Default)]
pub struct Speaker {
    turn: Cell<u32>,
    source: RefCell<Option<(w::AudioBufferSourceNode, w::GainNode)>>,
    element: RefCell<Option<w::HtmlAudioElement>>,

    files: RefCell<HashMap<String, ArrayBuffer>>,
    coming: RefCell<HashMap<String, Promise>>,
    ready: RefCell<HashMap<String, w::AudioBuffer>>,
    order: RefCell<VecDeque<String>>,
    pub asked: Cell<Option<f64>>,
}

type Tell = Rc<dyn Fn(Sound)>;

impl Speaker {
    pub fn new() -> Rc<Speaker> {
        SPEAKERS.set(SPEAKERS.get() + 1);
        Rc::new(Speaker::default())
    }

    fn ctx(&self) -> Option<w::AudioContext> {
        let ctx = system()?;
        if ctx.state() != w::AudioContextState::Running {
            let _ = ctx.resume();
        }
        Some(ctx)
    }

    pub fn make_ready(&self) {
        let _ = system();
    }

    pub fn open(&self) {
        let _ = self.ctx();
    }

    pub fn warm(self: &Rc<Self>, at: usize) {
        let Some(s) = EFFECTS.get(at).copied() else { return };
        let me = self.clone();
        js::later(30.0, move || {
            me.effect(s);
            me.warm(at + 1);
        });
    }

    fn effect(&self, s: Sfx) -> Option<w::AudioBuffer> {
        let key = format!("{s:?}");
        if let Some(b) = SHORT.with_borrow(|all| all.get(&key).cloned()) {
            return Some(b);
        }
        let b = buffer(&ts_audio::sfx::render(s, SFX_RATE), SFX_RATE)?;
        SHORT.with_borrow_mut(|all| all.insert(key, b.clone()));
        Some(b)
    }

    pub fn sfx(&self, s: Sfx) {
        let (Some(b), Some(ctx)) = (self.effect(s), self.ctx()) else { return };
        if let Ok(src) = ctx.create_buffer_source() {
            src.set_buffer(Some(&b));
            let _ = src.connect_with_audio_node(&ctx.destination());
            let _ = src.start();
            began(self.asked.take());
        }
    }

    pub fn rest(&self) {
        if let Some(c) = SYSTEM.with_borrow(|c| c.clone()) {
            let _ = c.suspend();
        }
    }

    pub fn hush(&self) {
        self.turn.set(self.turn.get() + 1);
        if let Some((s, g)) = self.source.borrow_mut().take() {
            let now = SYSTEM.with_borrow(|c| c.as_ref().map_or(0.0, |c| c.current_time()));
            let _ = g.gain().set_target_at_time(0.0, now, 0.004);
            #[allow(deprecated)]
            let _ = s.stop_with_when(now + 0.03);
        }
        if let Some(e) = &*self.element.borrow() {
            let _ = e.pause();
        }
    }

    pub fn preload(self: &Rc<Self>, url: String, done: impl FnOnce(bool) + 'static) {
        if !can_fetch(&url) {
            return done(false);
        }
        let me = self.clone();
        spawn_local(async move {
            let ok = me.sound(&url).await.is_some();
            done(ok);
        });
    }

    pub fn sound_of(self: &Rc<Self>, url: String, tell: impl FnOnce(Option<Recording>) + 'static) {
        let me = self.clone();
        spawn_local(async move {
            let b = if can_fetch(&url) { me.sound(&url).await } else { None };
            let samples = b.as_ref().and_then(|b| Some((b.sample_rate(), b.get_channel_data(0).ok()?)));
            tell(samples.map(|(rate, samples)| Recording { rate, samples: Rc::new(samples) }));
        });
    }

    pub fn forget(&self) {
        self.files.borrow_mut().clear();
        self.ready.borrow_mut().clear();
        self.order.borrow_mut().clear();
        SPEAKERS.set(SPEAKERS.get().saturating_sub(1));
        if SPEAKERS.get() == 0 {
            self.rest();
        }
    }

    fn have(&self, url: &str) -> Option<w::AudioBuffer> {
        self.ready.borrow().get(url).cloned()
    }

    fn keep(&self, url: &str, b: &w::AudioBuffer) {
        let mut order = self.order.borrow_mut();
        self.ready.borrow_mut().insert(url.to_string(), b.clone());
        order.push_back(url.to_string());
        while order.len() > KEEP {
            if let Some(old) = order.pop_front() {
                self.ready.borrow_mut().remove(&old);
            }
        }
    }

    async fn sound(self: &Rc<Self>, url: &str) -> Option<w::AudioBuffer> {
        if let Some(b) = self.have(url) {
            return Some(b);
        }
        let coming = self.coming.borrow().get(url).cloned();
        let job = coming.unwrap_or_else(|| {
            let (me, from) = (self.clone(), url.to_string());
            let p = future_to_promise(async move {
                let made = me.make(&from).await;
                me.coming.borrow_mut().remove(&from);
                Ok(made.map_or(JsValue::UNDEFINED, JsValue::from))
            });
            self.coming.borrow_mut().insert(url.to_string(), p.clone());
            p
        });
        JsFuture::from(job).await.ok()?.dyn_into().ok()
    }

    async fn make(&self, url: &str) -> Option<w::AudioBuffer> {
        let have = self.files.borrow().get(url).cloned();
        let file = match have {
            Some(f) => f,
            None => {
                let f = bytes(url).await?;
                self.files.borrow_mut().insert(url.to_string(), f.clone());
                f
            }
        };
        let b = decode(&file).await?;
        self.keep(url, &b);
        Some(b)
    }

    fn at_speed(&self, url: &str, b: w::AudioBuffer, speed: f32) -> w::AudioBuffer {
        if (speed - 1.0).abs() < 0.01 {
            return b;
        }
        let key = format!("{url}#{speed:.2}");
        if let Some(b) = self.have(&key) {
            return b;
        }
        let made = b.get_channel_data(0).ok().and_then(|v| buffer(&ts_audio::clip::slower(&v, speed, b.sample_rate()), b.sample_rate()));
        let Some(slow) = made else { return b };
        self.keep(&key, &slow);
        slow
    }

    pub fn play(self: &Rc<Self>, what: Play, tell: Tell) {
        self.hush();
        self.open();
        let asked = self.asked.take().filter(|_| what.wait == 0.0);
        let me = self.clone();
        let turn = self.turn.get();
        spawn_local(async move {
            for (i, clip) in what.clips.iter().enumerate() {
                let pause = if i == 0 { what.wait } else { what.gap };
                if pause > 0.0 {
                    let _ = JsFuture::from(js::sleep(f64::from(pause))).await;
                }
                let sound = if can_fetch(&clip.url) { me.sound(&clip.url).await } else { None };
                if me.turn.get() != turn {
                    return;
                }
                let begin = || {
                    if i == 0 {
                        began(asked);
                        tell(Sound::Started);
                    }
                    tell(Sound::At(i));
                };
                let done = match sound {
                    Some(b) => me.start(&me.at_speed(&clip.url, b, what.rate), &begin).await,
                    None => me.recording(&clip.url, what.rate, &begin).await,
                };
                if me.turn.get() != turn {
                    return;
                }
                if let Err(why) = done {
                    tell(Sound::Failed(why));
                    return;
                }
            }
            tell(Sound::Ended);
        });
    }

    async fn recording(&self, url: &str, rate: f32, begin: &dyn Fn()) -> Result<(), String> {
        let no = |_: JsValue| "The recording could not be loaded.".to_string();
        let el = match &mut *self.element.borrow_mut() {
            Some(el) => el.clone(),
            none => none.insert(w::HtmlAudioElement::new().map_err(no)?).clone(),
        };
        el.set_src(url);
        el.set_playback_rate(f64::from(rate));
        JsFuture::from(el.play().map_err(no)?).await.map_err(no)?;
        let done = once(&el, &["ended", "pause", "error"]);
        begin();
        let end = JsFuture::from(done).await.map_err(no)?;
        if js::get(&end, "type") == "error" { Err(no(end)) } else { Ok(()) }
    }

    async fn start(&self, b: &w::AudioBuffer, begin: &dyn Fn()) -> Result<(), String> {
        let no = || "Sound is not available in this browser.".to_string();
        let ctx = self.ctx().ok_or_else(no)?;
        if ctx.state() != w::AudioContextState::Running {
            if let Ok(p) = ctx.resume() {
                let _ = JsFuture::from(Promise::race(&Array::of2(&p, &js::sleep(400.0)))).await;
            }
            if ctx.state() != w::AudioContextState::Running {
                return Err("The browser blocks sound until you press something on the page.".into());
            }
        }
        let src = ctx.create_buffer_source().map_err(|_| no())?;
        let gain = ctx.create_gain().map_err(|_| no())?;
        src.set_buffer(Some(b));
        src.connect_with_audio_node(&gain).map_err(|_| no())?;
        gain.connect_with_audio_node(&ctx.destination()).map_err(|_| no())?;
        let done = once(&src, &["ended"]);
        *self.source.borrow_mut() = Some((src.clone(), gain));
        src.start().map_err(|_| no())?;
        begin();
        let _ = JsFuture::from(done).await;
        Ok(())
    }

    pub fn play_back(self: &Rc<Self>, r: Recording, tell: Tell) {
        self.hush();
        let me = self.clone();
        let turn = self.turn.get();
        self.open();
        spawn_local(async move {
            let begin = {
                let tell = tell.clone();
                move || tell(Sound::Started)
            };
            let done = match buffer(&r.samples, r.rate) {
                Some(b) => me.start(&b, &begin).await,
                None => Err("Sound is not available in this browser.".into()),
            };
            if me.turn.get() == turn {
                tell(done.map_or_else(Sound::Failed, |()| Sound::Ended));
            }
        });
    }
}

fn began(asked: Option<f64>) {
    if let Some(from) = asked {
        js::noted("tsumugu:sound", from);
    }
}

fn buffer(samples: &[f32], rate: f32) -> Option<w::AudioBuffer> {
    let b = w::AudioBuffer::new(&w::AudioBufferOptions::new(samples.len().max(1) as u32, rate)).ok()?;
    b.copy_to_channel_with_f32_array(&Float32Array::from(samples), 0).ok()?;
    Some(b)
}

fn once(target: &w::EventTarget, kinds: &[&str]) -> Promise {
    Promise::new(&mut |done, _| {
        let opts = js::object(&[("once", true.into())]);
        for k in kinds {
            js::call(target, "addEventListener", &[(*k).into(), done.clone().into(), opts.clone()]);
        }
    })
}

fn can_fetch(url: &str) -> bool {
    let origin = |u: &str| w::Url::new(u).map(|u| u.origin()).unwrap_or_default();
    let of = origin(url);
    url.starts_with("data:")
        || of.starts_with("http") && (of == origin(&js::module_url()) || js::win().location().origin().is_ok_and(|o| o == of))
}

async fn bytes(url: &str) -> Option<ArrayBuffer> {
    for wait in [0.0, 700.0] {
        if wait > 0.0 {
            let _ = JsFuture::from(js::sleep(wait)).await;
        }
        let Ok(r) = JsFuture::from(js::win().fetch_with_str(url)).await else { continue };
        let r: w::Response = r.dyn_into().ok()?;
        if r.status() >= 500 {
            continue;
        }
        if !r.ok() {
            return None;
        }
        if let Ok(b) = JsFuture::from(r.array_buffer().ok()?).await {
            return b.dyn_into().ok();
        }
    }
    None
}

async fn decode(file: &ArrayBuffer) -> Option<w::AudioBuffer> {
    thread_local!(static DECODER: Option<w::OfflineAudioContext> =
        w::OfflineAudioContext::new_with_number_of_channels_and_length_and_sample_rate(1, 1, RATE).ok());
    let job = DECODER.with(|d| d.as_ref()?.decode_audio_data(&file.slice_with_end(0, file.byte_length())).ok())?;
    let all: w::AudioBuffer = JsFuture::from(job).await.ok()?.dyn_into().ok()?;
    buffer(&ts_audio::clip::cut(&all.get_channel_data(0).ok()?, all.sample_rate()), all.sample_rate())
}
