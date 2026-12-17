//! Microphone, speech recognition, camera and photo files.

use super::js;
use crate::app::{Heard, Image, Mic, Photo, Recording};
use js_sys::{Array, Function, Promise};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys as w;

type TellMic = Rc<dyn Fn(Mic)>;

#[derive(Default)]
pub struct Recorder {
    stream: RefCell<Option<w::MediaStream>>,
    ctx: RefCell<Option<w::AudioContext>>,
    active: RefCell<Option<w::MediaRecorder>>,
    turn: Cell<u32>,
}

async fn media(constraints: JsValue) -> Result<w::MediaStream, Mic> {
    let none = || Mic::Unsupported("This browser gives pages no access to the microphone or camera here.".into());
    let devices = js::get(&js::win().navigator(), "mediaDevices");
    if devices.is_undefined() {
        return Err(none());
    }
    let p = js::call(&devices, "getUserMedia", &[constraints]).ok_or_else(none)?;
    match JsFuture::from(p.unchecked_into::<Promise>()).await {
        Ok(s) => s.dyn_into().map_err(|_| none()),
        Err(e) => Err(match js::get(&e, "name").as_string().as_deref() {
            Some("NotAllowedError" | "SecurityError") => Mic::Denied,
            Some("NotFoundError" | "OverconstrainedError") => Mic::Unsupported("No microphone or camera was found on this device.".into()),
            Some("NotReadableError") => Mic::Unsupported("Another program is using the microphone or camera.".into()),
            _ => none(),
        }),
    }
}

impl Recorder {
    async fn open(&self) -> Result<w::MediaStream, Mic> {
        let live = |s: &w::MediaStream| js::get(s, "active").as_bool().unwrap_or(false);
        if let Some(s) = self.stream.borrow().clone().filter(live) {
            return Ok(s);
        }
        // The browser's clean-up filters bend the pitch of the voice, so they are off.
        let s = media(js::parse(r#"{"audio":{"echoCancellation":false,"noiseSuppression":false,"autoGainControl":false}}"#)).await?;
        *self.stream.borrow_mut() = Some(s.clone());
        Ok(s)
    }

    pub fn prepare(self: &Rc<Self>, tell: TellMic) {
        let me = self.clone();
        spawn_local(async move {
            if let Err(e) = me.open().await {
                tell(e);
            }
        });
    }

    pub fn record(self: &Rc<Self>, max_ms: f64, tell: TellMic) {
        self.stop();
        let turn = self.turn.get() + 1;
        self.turn.set(turn);
        let me = self.clone();
        // Made while the tap is being handled, so that the browser allows it.
        if self.ctx.borrow().is_none() {
            *self.ctx.borrow_mut() = w::AudioContext::new().ok();
        }
        spawn_local(async move {
            match me.run(max_ms, turn, &tell).await {
                Ok(r) => tell(Mic::Done(r)),
                Err(e) => tell(e),
            }
            // The browser shows that the microphone is in use, so it is let go after a while.
            let _ = JsFuture::from(js::sleep(15_000.0)).await;
            if me.turn.get() == turn {
                me.close();
            }
        });
    }

    async fn run(&self, max_ms: f64, turn: u32, tell: &TellMic) -> Result<Recording, Mic> {
        let no = |m: &str| Mic::Unsupported(m.into());
        let stream = self.open().await?;
        let ctx = self.ctx.borrow().clone().ok_or_else(|| no("This browser cannot work with sound."))?;
        let _ = ctx.resume();
        let rec = w::MediaRecorder::new_with_media_stream(&stream).map_err(|_| no("This browser cannot record sound."))?;
        let parts = Array::new();
        let keep = {
            let parts = parts.clone();
            Closure::<dyn FnMut(w::BlobEvent)>::new(move |e: w::BlobEvent| {
                if let Some(b) = e.data() {
                    parts.push(&b);
                }
            })
        };
        rec.set_ondataavailable(Some(keep.as_ref().unchecked_ref()));
        let ended = Promise::new(&mut |yes, _| rec.set_onstop(Some(&yes)));
        rec.start().map_err(|_| no("Recording could not begin."))?;
        *self.active.borrow_mut() = Some(rec.clone());
        tell(Mic::Recording);
        self.meter(&ctx, &stream, &rec, turn, tell);
        {
            let rec = rec.clone();
            js::later(max_ms, move || {
                if rec.state() == w::RecordingState::Recording {
                    let _ = rec.stop();
                }
            });
        }
        let _ = JsFuture::from(ended).await;
        let blob = w::Blob::new_with_blob_sequence(&parts).map_err(|_| no("The recording is empty."))?;
        let bytes = JsFuture::from(blob.array_buffer()).await.map_err(|_| no("The recording could not be read."))?;
        let p = ctx.decode_audio_data(bytes.unchecked_ref()).map_err(|_| no("The recording could not be read."))?;
        let b: w::AudioBuffer = JsFuture::from(p).await.map_err(|_| no("The recording is empty."))?.unchecked_into();
        let samples = b.get_channel_data(0).map_err(|_| no("The recording is empty."))?;
        Ok(Recording { rate: b.sample_rate(), samples: Rc::new(samples) })
    }

    fn meter(&self, ctx: &w::AudioContext, stream: &w::MediaStream, rec: &w::MediaRecorder, turn: u32, tell: &TellMic) {
        let (Ok(src), Ok(an)) = (ctx.create_media_stream_source(stream), ctx.create_analyser()) else { return };
        an.set_fft_size(1024);
        let _ = src.connect_with_audio_node(&an);
        let (rec, tell) = (rec.clone(), tell.clone());
        spawn_local(async move {
            let mut buf = vec![0.0f32; 1024];
            while rec.state() == w::RecordingState::Recording {
                an.get_float_time_domain_data(&mut buf);
                let rms = (buf.iter().map(|x| x * x).sum::<f32>() / buf.len() as f32).sqrt();
                tell(Mic::Level((rms * 4.0).min(1.0)));
                let _ = JsFuture::from(js::sleep(70.0)).await;
            }
            let _ = src.disconnect();
            let _ = turn;
        });
    }

    pub fn stop(&self) {
        if let Some(r) = self.active.borrow_mut().take()
            && r.state() == w::RecordingState::Recording
        {
            let _ = r.stop();
        }
    }
    pub fn close(&self) {
        self.stop();
        if let Some(s) = self.stream.borrow_mut().take() {
            stop_tracks(&s);
        }
    }
}

fn stop_tracks(s: &w::MediaStream) {
    for t in s.get_tracks().iter() {
        js::call(&t, "stop", &[]);
    }
}

// ---------------------------------------------------------------- speech recognition

#[derive(Default)]
pub struct Ear(RefCell<Option<JsValue>>);

impl Ear {
    /// Starts the browser's speech recognition for Taiwan Mandarin.
    pub fn listen(&self, tell: Rc<dyn Fn(Heard)>) {
        self.stop();
        let win: JsValue = js::win().into();
        let make = [js::get(&win, "SpeechRecognition"), js::get(&win, "webkitSpeechRecognition")].into_iter().find(JsValue::is_function);
        let Some(r) = make.and_then(|f| js_sys::Reflect::construct(f.unchecked_ref::<Function>(), &Array::new()).ok()) else {
            tell(Heard::Unsupported);
            return;
        };
        js::set(&r, "lang", &"cmn-Hant-TW".into());
        js::set(&r, "interimResults", &true.into());
        js::set(&r, "continuous", &false.into());
        let finished = Rc::new(Cell::new(false));
        let on = |name: &str, f: Box<dyn FnMut(JsValue)>| {
            let c = Closure::<dyn FnMut(JsValue)>::wrap(f);
            js::set(&r, name, c.as_ref());
            // The recogniser lives as long as the page needs it, and so does its handler.
            c.forget();
        };
        {
            let tell = tell.clone();
            on("onstart", Box::new(move |_| tell(Heard::Listening)));
        }
        {
            let (tell, finished) = (tell.clone(), finished.clone());
            on(
                "onresult",
                Box::new(move |e| {
                    let list = js::get(&e, "results");
                    let n = js::get(&list, "length").as_f64().unwrap_or(0.0) as u32;
                    let (mut text, mut last) = (String::new(), false);
                    for i in 0..n {
                        let res = js::get(&list, &i.to_string());
                        text.push_str(&js::get(&js::get(&res, "0"), "transcript").as_string().unwrap_or_default());
                        last = js::get(&res, "isFinal").as_bool().unwrap_or(false);
                    }
                    if last {
                        finished.set(true);
                        tell(Heard::Final(text));
                    } else {
                        tell(Heard::Partial(text));
                    }
                }),
            );
        }
        {
            let (tell, finished) = (tell.clone(), finished.clone());
            on(
                "onerror",
                Box::new(move |e| {
                    finished.set(true);
                    tell(match js::get(&e, "error").as_string().as_deref() {
                        Some("not-allowed") => Heard::Denied,
                        Some("service-not-allowed" | "language-not-supported") => Heard::Unsupported,
                        Some("network") => Heard::Network,
                        _ => Heard::NoSpeech,
                    });
                }),
            );
        }
        {
            let tell = tell.clone();
            on(
                "onend",
                Box::new(move |_| {
                    if !finished.replace(true) {
                        tell(Heard::NoSpeech);
                    }
                }),
            );
        }
        if js::call(&r, "start", &[]).is_none() {
            tell(Heard::Unsupported);
            return;
        }
        *self.0.borrow_mut() = Some(r);
    }
    pub fn stop(&self) {
        if let Some(r) = self.0.borrow_mut().take() {
            js::call(&r, "stop", &[]);
        }
    }
}

/// True when the browser offers speech recognition.
pub fn can_listen() -> bool {
    let win: JsValue = js::win().into();
    js::get(&win, "SpeechRecognition").is_function() || js::get(&win, "webkitSpeechRecognition").is_function()
}

// ---------------------------------------------------------------- pictures

#[derive(Default)]
pub struct Eye {
    pub stream: RefCell<Option<w::MediaStream>>,
}

type TellPhoto = Rc<dyn Fn(Photo)>;

impl Eye {
    pub fn open(self: &Rc<Self>, tell: TellPhoto) {
        let me = self.clone();
        spawn_local(async move {
            let want = js::parse(r#"{"video":{"facingMode":"environment","width":{"ideal":1280}}}"#);
            match media(want).await {
                Ok(s) => {
                    me.close();
                    *me.stream.borrow_mut() = Some(s);
                    tell(Photo::Open);
                }
                Err(Mic::Denied) => tell(Photo::Denied),
                Err(Mic::Unsupported(m)) => tell(Photo::Unsupported(m)),
                Err(_) => {}
            }
        });
    }
    pub fn close(&self) {
        if let Some(s) = self.stream.borrow_mut().take() {
            stop_tracks(&s);
        }
    }
    /// Shows the camera in every `<video data-camera>`.
    pub fn attach(&self, root: &w::ShadowRoot) {
        let Some(s) = self.stream.borrow().clone() else { return };
        let Ok(Some(v)) = root.query_selector("video[data-camera]") else { return };
        let v: w::HtmlVideoElement = v.unchecked_into();
        if v.src_object().is_none() {
            let _ = v.set_attribute("playsinline", "");
            v.set_muted(true);
            v.set_src_object(Some(&s));
            let _ = v.play();
        }
    }
    pub fn snap(&self, root: &w::ShadowRoot, max_side: u32, tell: &TellPhoto) {
        let shot = root.query_selector("video[data-camera]").ok().flatten().and_then(|v| {
            let v: w::HtmlVideoElement = v.unchecked_into();
            pixels(v.as_ref(), v.video_width(), v.video_height(), max_side)
        });
        tell(shot.map_or_else(|| Photo::Unsupported("The camera has no picture yet. Try again.".into()), Photo::Taken));
    }
}

/// Reads pixels from a video, an image or a bitmap, made smaller when needed.
fn pixels(from: &JsValue, w0: u32, h0: u32, max_side: u32) -> Option<Image> {
    if w0 == 0 || h0 == 0 {
        return None;
    }
    let k = (f64::from(max_side) / f64::from(w0.max(h0))).min(1.0);
    let (wd, hg) = ((f64::from(w0) * k).round().max(1.0), (f64::from(h0) * k).round().max(1.0));
    let c: w::HtmlCanvasElement = js::doc().create_element("canvas").ok()?.unchecked_into();
    c.set_width(wd as u32);
    c.set_height(hg as u32);
    let ctx: w::CanvasRenderingContext2d = c.get_context("2d").ok()??.unchecked_into();
    js::call(&ctx, "drawImage", &[from.clone(), 0.into(), 0.into(), wd.into(), hg.into()])?;
    let d = ctx.get_image_data(0.0, 0.0, wd, hg).ok()?;
    Some(Image { w: wd as u32, h: hg as u32, rgba: Rc::new(d.data().0) })
}

/// Opens the file dialog and reads the chosen photo.
pub fn pick_photo(max_side: u32, tell: TellPhoto) {
    let Ok(el) = js::doc().create_element("input") else { return };
    let el: w::HtmlInputElement = el.unchecked_into();
    el.set_type("file");
    el.set_accept("image/*");
    let file = el.clone();
    let f = Closure::once_into_js(move || {
        let Some(f) = file.files().and_then(|l| l.get(0)) else { return };
        spawn_local(async move {
            let bad = || Photo::Unsupported("This file is not a picture this browser can read.".into());
            let Some(p) = js::call(&js::win(), "createImageBitmap", &[f.into()]) else { return tell(bad()) };
            let Ok(b) = JsFuture::from(p.unchecked_into::<Promise>()).await else { return tell(bad()) };
            let size = |n: &str| js::get(&b, n).as_f64().unwrap_or(0.0) as u32;
            tell(pixels(&b, size("width"), size("height"), max_side).map_or_else(bad, Photo::Taken));
        });
    });
    el.set_onchange(Some(f.unchecked_ref()));
    el.click();
}
