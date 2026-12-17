//! Plays recordings, the device's Taiwan voice, the computer voices and the game sounds.

use super::js;
use crate::app::{Clip, Play, Recording, Sfx, Sound, Source, Voice};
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
    born: Cell<f64>,
    /// Keeps the utterance alive: browsers drop it, and its events, when nothing holds it.
    utterance: RefCell<Option<w::SpeechSynthesisUtterance>>,
}

type Tell = Rc<dyn Fn(Sound)>;

fn synth() -> Option<w::SpeechSynthesis> {
    js::win().speech_synthesis().ok()
}

/// A Taiwan Mandarin voice of this device or browser.
fn taiwan_voice(online: bool) -> Option<w::SpeechSynthesisVoice> {
    let all: Vec<w::SpeechSynthesisVoice> = synth()?.get_voices().iter().filter_map(|v| v.dyn_into().ok()).collect();
    let fits = |v: &&w::SpeechSynthesisVoice| {
        let l = v.lang().to_lowercase().replace('_', "-");
        (l == "zh-tw" || l.starts_with("cmn-tw") || l.starts_with("cmn-hant-tw") || l.starts_with("zh-hant-tw"))
            && (online || v.local_service())
    };
    // A voice on the device starts at once and works without a connection.
    all.iter().filter(fits).find(|v| v.local_service()).or_else(|| all.iter().find(fits)).cloned()
}

impl Speaker {
    pub fn new() -> Rc<Speaker> {
        let s = Rc::new(Speaker::default());
        s.born.set(js::now());
        // The first call makes some browsers start loading their voices.
        if let Some(y) = synth() {
            let _ = y.get_voices();
        }
        s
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
        if self.utterance.borrow_mut().take().is_some()
            && let Some(y) = synth()
        {
            y.cancel();
        }
    }

    pub fn play(self: &Rc<Self>, what: Play, online: bool, tell: Tell) {
        self.hush();
        let me = self.clone();
        let turn = self.turn.get();
        // Made while the tap is being handled, so that the browser allows sound.
        let _ = self.ctx();
        spawn_local(async move {
            let mut started = false;
            for (i, clip) in what.clips.iter().enumerate() {
                if i > 0 && what.gap > 0.0 {
                    let _ = JsFuture::from(js::sleep(f64::from(what.gap))).await;
                }
                if me.turn.get() != turn {
                    return;
                }
                let begin = {
                    let tell = tell.clone();
                    move |from: Source| {
                        if !started {
                            tell(Sound::Started(from));
                        }
                        tell(Sound::At(i));
                    }
                };
                let r = me.clip(clip, &what, online, turn, &begin).await;
                started = true;
                if me.turn.get() != turn {
                    return;
                }
                if let Err(e) = r {
                    tell(Sound::Failed(e));
                    return;
                }
            }
            tell(Sound::Ended);
        });
    }

    async fn clip(&self, c: &Clip, what: &Play, online: bool, turn: u32, begin: &dyn Fn(Source)) -> Result<(), String> {
        if what.voice == Voice::Auto {
            if let Some(url) = &c.url
                && self.recording(url, what.rate, begin).await.is_ok()
            {
                return Ok(());
            }
            if self.turn.get() != turn {
                return Ok(());
            }
            // Some browsers list their voices a moment after the page has loaded.
            while taiwan_voice(online).is_none() && js::now() - self.born.get() < 700.0 {
                let _ = JsFuture::from(js::sleep(60.0)).await;
            }
            if self.turn.get() != turn {
                return Ok(());
            }
            if let Some(v) = taiwan_voice(online)
                && self.system(&c.text, &v, what.rate, turn, begin).await
            {
                return Ok(());
            }
            if self.turn.get() != turn {
                return Ok(());
            }
        }
        let n = match what.voice {
            Voice::Auto => 1,
            Voice::Computer(n) => n,
        };
        self.computer(c, n, what.rate, begin).await
    }

    async fn recording(&self, url: &str, rate: f32, begin: &dyn Fn(Source)) -> Result<(), ()> {
        let el = w::HtmlAudioElement::new_with_src(url).map_err(|_| ())?;
        el.set_playback_rate(f64::from(rate));
        *self.element.borrow_mut() = Some(el.clone());
        let done = once(&el, &["ended", "pause"], &["error"]);
        JsFuture::from(el.play().map_err(|_| ())?).await.map_err(|_| ())?;
        begin(Source::Recording);
        JsFuture::from(done).await.map(|_| ()).map_err(|_| ())
    }

    /// True when the voice spoke. False when it could not, so another voice should.
    async fn system(&self, text: &str, v: &w::SpeechSynthesisVoice, rate: f32, turn: u32, begin: &dyn Fn(Source)) -> bool {
        let (Some(y), Ok(u)) = (synth(), w::SpeechSynthesisUtterance::new_with_text(text)) else { return false };
        u.set_voice(Some(v));
        u.set_lang(&v.lang());
        u.set_rate(rate);
        y.cancel();
        *self.utterance.borrow_mut() = Some(u.clone());
        let started = once(&u, &["start"], &["error"]);
        let ended = once(&u, &["end"], &["error"]);
        y.speak(&u);
        // Some browsers accept the request and then stay silent.
        let first = JsFuture::from(Promise::race(&Array::of2(&started, &js::sleep(1800.0)))).await;
        if first.is_err() || self.turn.get() != turn || !(y.speaking() || first.as_ref().is_ok_and(|v| v.is_object())) {
            if self.turn.get() == turn {
                y.cancel();
            }
            return self.turn.get() != turn;
        }
        begin(Source::System);
        let longest = 4000.0 + 700.0 * text.chars().count() as f64 / f64::from(rate.max(0.3));
        let _ = JsFuture::from(Promise::race(&Array::of2(&ended, &js::sleep(longest)))).await;
        true
    }

    async fn computer(&self, c: &Clip, voice: u8, rate: f32, begin: &dyn Fn(Source)) -> Result<(), String> {
        let voices = ts_audio::synth::voices();
        let v = &voices[usize::from(voice) % voices.len()];
        let syl: Vec<(&str, u8)> = c.syl.iter().map(|(s, t)| (s.as_str(), *t)).collect();
        if syl.is_empty() {
            return Err("There is no reading for this text, so it cannot be played.".into());
        }
        let samples = ts_audio::synth::say(&syl, v, RATE);
        // The synthesiser speaks at its own speed; a slower rate stretches time, not pitch.
        let samples = if (rate - 1.0).abs() < 0.02 { samples } else { stretch(&samples, 1.0 / rate.clamp(0.4, 2.0)) };
        self.samples(&samples, RATE, &|| begin(Source::Computer)).await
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
                move || tell(Sound::Started(Source::Recording))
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

/// Makes sound `k` times as long without changing its pitch, by overlapping short windows
/// that are lined up where the waves agree best.
fn stretch(x: &[f32], k: f32) -> Vec<f32> {
    const WIN: usize = 720;
    const HOP: usize = 360;
    const SEEK: usize = 160;
    if x.len() < WIN * 2 {
        return x.to_vec();
    }
    let n = (x.len() as f32 * k) as usize;
    let mut out = vec![0.0f32; n + WIN];
    let hann: Vec<f32> = (0..WIN).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / WIN as f32).cos()).collect();
    let mut prev = 0usize;
    let mut at = 0usize;
    while at < n {
        let want = (at as f32 / k) as usize;
        let mut from = want.min(x.len() - WIN);
        if at > 0 {
            // Where the previous window would have gone on.
            let tail = (prev + HOP).min(x.len() - WIN);
            let lo = from.saturating_sub(SEEK);
            let hi = (from + SEEK).min(x.len() - WIN);
            let score = |p: usize| (0..HOP).step_by(3).map(|i| x[p + i] * x[tail + i]).sum::<f32>();
            from = (lo..=hi).step_by(2).max_by(|a, b| score(*a).total_cmp(&score(*b))).unwrap_or(from);
        }
        for i in 0..WIN {
            out[at + i] += x[from + i] * hann[i];
        }
        prev = from;
        at += HOP;
    }
    out.truncate(n);
    out
}
