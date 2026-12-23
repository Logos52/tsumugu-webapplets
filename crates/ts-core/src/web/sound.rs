use super::js;
use crate::app::{Play, Recording, Sfx, Sound};
use js_sys::{Array, Float32Array, Promise};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, future_to_promise, spawn_local};
use web_sys as w;

const RATE: f32 = 24_000.0;

#[derive(Default)]
pub struct Speaker {
    ctx: RefCell<Option<w::AudioContext>>,
    sfx: RefCell<HashMap<String, w::AudioBuffer>>,

    turn: Cell<u32>,
    source: RefCell<Option<w::AudioBufferSourceNode>>,
    element: RefCell<Option<w::HtmlAudioElement>>,
    files: RefCell<HashMap<String, Promise>>,
}

type Tell = Rc<dyn Fn(Sound)>;

impl Speaker {
    pub fn new() -> Rc<Speaker> {
        Rc::new(Speaker::default())
    }

    fn ctx(&self) -> Option<w::AudioContext> {
        let mut c = self.ctx.borrow_mut();
        if c.is_none() {
            *c = w::AudioContext::new().ok();
        }
        let ctx = c.clone()?;
        if ctx.state() == w::AudioContextState::Suspended {
            let _ = ctx.resume();
        }
        Some(ctx)
    }

    pub fn open(&self) {
        let _ = self.ctx();
    }

    fn buffer(ctx: &w::AudioContext, samples: &[f32], rate: f32) -> Option<w::AudioBuffer> {
        let b = ctx.create_buffer(1, samples.len().max(1) as u32, rate).ok()?;
        b.copy_to_channel_with_f32_array(&Float32Array::from(samples), 0).ok()?;
        Some(b)
    }

    pub fn sfx(self: &Rc<Self>, s: Sfx) {
        let key = format!("{s:?}");
        let have = self.sfx.borrow().get(&key).cloned();
        if let Some(b) = have {
            return self.sound(&b);
        }
        let me = self.clone();
        js::after_the_next_frame(move || {
            let made = me.ctx().and_then(|ctx| Self::buffer(&ctx, &ts_audio::sfx::render(s, RATE), RATE));
            if let Some(b) = made {
                me.sound(&b);
                me.sfx.borrow_mut().insert(key, b);
            }
        });
    }

    fn sound(&self, b: &w::AudioBuffer) {
        let Some(ctx) = self.ctx() else { return };
        if let Ok(src) = ctx.create_buffer_source() {
            src.set_buffer(Some(b));
            let _ = src.connect_with_audio_node(&ctx.destination());
            let _ = src.start();
        }
    }

    pub fn hush(&self) {
        self.turn.set(self.turn.get() + 1);
        if let Some(s) = self.source.borrow_mut().take() {
            #[allow(deprecated)]
            let _ = s.stop();
        }
        if let Some(e) = &*self.element.borrow() {
            let _ = e.pause();
        }
    }

    pub fn preload(self: &Rc<Self>, url: String, ready: impl FnOnce() + 'static) {
        if !can_fetch(&url) || self.files.borrow().contains_key(&url) {
            return;
        }
        let (me, from) = (self.clone(), url.clone());
        let file = future_to_promise(async move {
            let blob = match blob_address(&from).await {
                Ok(blob) => blob,
                Err(TryAgain) => {
                    me.files.borrow_mut().remove(&from);
                    None
                }
            };
            if blob.is_some() {
                ready();
            }
            Ok(blob.map_or(JsValue::UNDEFINED, JsValue::from))
        });
        self.files.borrow_mut().insert(url, file);
    }

    pub fn forget(&self) {
        self.files.borrow_mut().drain().for_each(|(_, f)| revoke(f));
    }

    async fn address(&self, url: &str) -> String {
        let file = self.files.borrow().get(url).cloned();
        let Some(f) = file else { return url.to_string() };
        let ready = JsFuture::from(f).await.ok().and_then(|v| v.as_string());
        ready.unwrap_or_else(|| url.to_string())
    }

    pub fn play(self: &Rc<Self>, what: Play, tell: Tell) {
        self.hush();
        let me = self.clone();
        let turn = self.turn.get();
        spawn_local(async move {
            for (i, clip) in what.clips.iter().enumerate() {
                let pause = if i == 0 { what.wait } else { what.gap };
                if pause > 0.0 {
                    let _ = JsFuture::from(js::sleep(f64::from(pause))).await;
                }
                let address = me.address(&clip.url).await;
                if me.turn.get() != turn {
                    return;
                }
                let begun = Cell::new(false);
                let begin = || {
                    begun.set(true);
                    if i == 0 {
                        tell(Sound::Started);
                    }
                    tell(Sound::At(i));
                };
                let mut done = me.recording(&address, what.rate, &begin).await;
                let refused = done.is_err() && !begun.get() && address != clip.url;
                if refused && me.turn.get() == turn {
                    done = me.recording(&clip.url, what.rate, &begin).await;
                }
                if me.turn.get() != turn {
                    return;
                }
                if done.is_err() {
                    tell(Sound::Failed("The recording could not be loaded.".into()));
                    return;
                }
            }
            tell(Sound::Ended);
        });
    }

    async fn recording(&self, url: &str, rate: f32, begin: &dyn Fn()) -> Result<(), ()> {
        let el = match &mut *self.element.borrow_mut() {
            Some(el) => el.clone(),
            none => none.insert(w::HtmlAudioElement::new().map_err(|_| ())?).clone(),
        };
        el.set_src(url);
        el.set_playback_rate(f64::from(rate));
        JsFuture::from(el.play().map_err(|_| ())?).await.map_err(|_| ())?;
        let done = once(&el, &["ended", "pause", "error"]);
        begin();
        let end = JsFuture::from(done).await.map_err(|_| ())?;
        if js::get(&end, "type") == "error" { Err(()) } else { Ok(()) }
    }

    async fn samples(&self, samples: &[f32], rate: f32, begin: &dyn Fn()) -> Result<(), String> {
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
        let b = Self::buffer(&ctx, samples, rate).ok_or_else(no)?;
        let src = ctx.create_buffer_source().map_err(|_| no())?;
        src.set_buffer(Some(&b));
        src.connect_with_audio_node(&ctx.destination()).map_err(|_| no())?;
        let done = once(&src, &["ended"]);
        *self.source.borrow_mut() = Some(src.clone());
        src.start().map_err(|_| no())?;
        begin();
        let _ = JsFuture::from(done).await;
        Ok(())
    }

    pub fn play_back(self: &Rc<Self>, r: Recording, tell: Tell) {
        self.hush();
        let me = self.clone();
        let turn = self.turn.get();
        let _ = self.ctx();
        spawn_local(async move {
            let begin = {
                let tell = tell.clone();
                move || tell(Sound::Started)
            };
            let done = me.samples(&r.samples, r.rate, &begin).await;
            if me.turn.get() == turn {
                tell(done.map_or_else(Sound::Failed, |()| Sound::Ended));
            }
        });
    }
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
    of.starts_with("http") && (of == origin(&js::module_url()) || js::win().location().origin().is_ok_and(|o| o == of))
}

struct TryAgain;

async fn blob_address(url: &str) -> Result<Option<String>, TryAgain> {
    let no = |_: JsValue| TryAgain;
    let r: w::Response = JsFuture::from(js::win().fetch_with_str(url)).await.map_err(no)?.dyn_into().map_err(no)?;
    if r.status() >= 500 {
        return Err(TryAgain);
    }
    if !r.ok() {
        return Ok(None);
    }
    let blob: w::Blob = JsFuture::from(r.blob().map_err(no)?).await.map_err(no)?.dyn_into().map_err(no)?;
    Ok(w::Url::create_object_url_with_blob(&blob).ok())
}

fn revoke(file: Promise) {
    spawn_local(async move {
        if let Some(u) = JsFuture::from(file).await.ok().and_then(|v| v.as_string()) {
            let _ = w::Url::revoke_object_url(&u);
        }
    });
}
