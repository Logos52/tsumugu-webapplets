//! Plays recordings, what the learner recorded, and the game sounds. Nothing here speaks by
//! itself: there are no computer voices, and the speech of the device is not used.

use super::js;
use crate::app::{Play, Recording, Sfx, Sound};
use js_sys::{Array, Float32Array, Promise};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys as w;

const RATE: f32 = 24_000.0;

#[derive(Default)]
pub struct Speaker {
    ctx: RefCell<Option<w::AudioContext>>,
    sfx: RefCell<HashMap<String, w::AudioBuffer>>,
    /// Counts requests. A request that is no longer the newest stops by itself.
    turn: Cell<u32>,
    source: RefCell<Option<w::AudioBufferSourceNode>>,
    element: RefCell<Option<w::HtmlAudioElement>>,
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

    fn buffer(ctx: &w::AudioContext, samples: &[f32], rate: f32) -> Option<w::AudioBuffer> {
        let b = ctx.create_buffer(1, samples.len().max(1) as u32, rate).ok()?;
        b.copy_to_channel_with_f32_array(&Float32Array::from(samples), 0).ok()?;
        Some(b)
    }

    pub fn sfx(&self, s: Sfx) {
        let Some(ctx) = self.ctx() else { return };
        let key = format!("{s:?}");
        let have = self.sfx.borrow().get(&key).cloned();
        let Some(b) = have.or_else(|| {
            let b = Self::buffer(&ctx, &ts_audio::sfx::render(s, RATE), RATE)?;
            self.sfx.borrow_mut().insert(key, b.clone());
            Some(b)
        }) else {
            return;
        };
        if let Ok(src) = ctx.create_buffer_source() {
            src.set_buffer(Some(&b));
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
        if let Some(e) = self.element.borrow_mut().take() {
            let _ = e.pause();
        }
    }

    pub fn play(self: &Rc<Self>, what: Play, tell: Tell) {
        self.hush();
        let me = self.clone();
        let turn = self.turn.get();
        spawn_local(async move {
            for (i, clip) in what.clips.iter().enumerate() {
                if i > 0 && what.gap > 0.0 {
                    let _ = JsFuture::from(js::sleep(f64::from(what.gap))).await;
                }
                if me.turn.get() != turn {
                    return;
                }
                let begin = || {
                    if i == 0 {
                        tell(Sound::Started);
                    }
                    tell(Sound::At(i));
                };
                let done = me.recording(&clip.url, what.rate, &begin).await;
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
        let el = w::HtmlAudioElement::new_with_src(url).map_err(|_| ())?;
        el.set_playback_rate(f64::from(rate));
        *self.element.borrow_mut() = Some(el.clone());
        let done = once(&el, &["ended", "pause"], &["error"]);
        JsFuture::from(el.play().map_err(|_| ())?).await.map_err(|_| ())?;
        begin();
        JsFuture::from(done).await.map(|_| ()).map_err(|_| ())
    }

    async fn samples(&self, samples: &[f32], rate: f32, begin: &dyn Fn()) -> Result<(), String> {
        let no = || "Sound is not available in this browser.".to_string();
        let ctx = self.ctx().ok_or_else(no)?;
        if ctx.state() != w::AudioContextState::Running {
            // Without a tap on the page first, this never ends, so it is not waited for long.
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
        let done = once(&src, &["ended"], &[]);
        *self.source.borrow_mut() = Some(src.clone());
        src.start().map_err(|_| no())?;
        begin();
        let _ = JsFuture::from(done).await;
        Ok(())
    }

    /// Plays what the learner recorded.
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

/// A promise that ends with the event at the first of `good`, and fails at the first of `bad`.
fn once(target: &w::EventTarget, good: &[&str], bad: &[&str]) -> Promise {
    Promise::new(&mut |yes, no| {
        let opts = js::object(&[("once", true.into())]);
        for k in good {
            js::call(target, "addEventListener", &[(*k).into(), yes.clone().into(), opts.clone()]);
        }
        for k in bad {
            js::call(target, "addEventListener", &[(*k).into(), no.clone().into(), opts.clone()]);
        }
    })
}
