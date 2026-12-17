//! Drives a Chromium browser over the DevTools protocol, and serves `dist/` to it.

use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use tungstenite::{Message, WebSocket};

/// A folder served on this computer, with pages added that exist only in memory.
#[derive(Clone)]
pub struct Site {
    port: u16,
    pages: Arc<Mutex<HashMap<String, String>>>,
}

impl Site {
    /// Serves until the program ends. Port 0 takes a free port.
    pub fn serve(dir: PathBuf, port: u16) -> Result<Site, String> {
        let l = TcpListener::bind(("127.0.0.1", port)).map_err(|e| format!("port {port}: {e}"))?;
        let port = l.local_addr().map_err(|e| e.to_string())?.port();
        let site = Site { port, pages: Arc::default() };
        let me = site.clone();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let (me, dir) = (me.clone(), dir.clone());
                std::thread::spawn(move || {
                    let _ = me.answer(s, &dir);
                });
            }
        });
        Ok(site)
    }
    /// The full address of a path such as `/smoke/`.
    pub fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }
    /// Whether an address belongs to this server.
    pub fn has(&self, url: &str) -> bool {
        url.strip_prefix(&self.url("")).is_some_and(|rest| rest.starts_with('/'))
    }
    /// Adds an HTML page at a path. It hides a file with the same path.
    pub fn put(&self, path: &str, html: String) {
        self.pages.lock().unwrap_or_else(PoisonError::into_inner).insert(path.to_string(), html);
    }

    fn answer(&self, mut s: TcpStream, dir: &Path) -> std::io::Result<()> {
        s.set_nodelay(true)?;
        let mut r = BufReader::new(s.try_clone()?);
        loop {
            let mut first = String::new();
            if r.read_line(&mut first)? == 0 {
                return Ok(());
            }
            loop {
                let mut h = String::new();
                if r.read_line(&mut h)? == 0 || h.trim().is_empty() {
                    break;
                }
            }
            let path = decode(first.split(' ').nth(1).unwrap_or("/").split('?').next().unwrap_or("/"));
            let mut file = dir.join(path.trim_start_matches('/'));
            if path.contains("..") {
                file = dir.join("none");
            }
            if file.is_dir() {
                file = file.join("index.html");
            }
            let page = self.pages.lock().unwrap_or_else(PoisonError::into_inner).get(&path).cloned();
            let kind = match file.extension().and_then(|e| e.to_str()).unwrap_or("") {
                "html" => "text/html; charset=utf-8",
                "js" => "text/javascript; charset=utf-8",
                "wasm" => "application/wasm",
                "json" => "application/json; charset=utf-8",
                "css" => "text/css; charset=utf-8",
                "woff2" => "font/woff2",
                "svg" => "image/svg+xml",
                "png" => "image/png",
                _ => "application/octet-stream",
            };
            let made = page.is_some();
            let (code, body) = match page.map(String::into_bytes).map_or_else(|| fs::read(&file), Ok) {
                Ok(b) => ("200 OK", b),
                Err(_) => ("404 Not Found", b"not found".to_vec()),
            };
            // Files do not change while a browser runs, but a page in memory may.
            let keep = if made { "no-store" } else { "max-age=600" };
            // One write for both parts, so that the system does not hold the second one back.
            let mut all =
                format!("HTTP/1.1 {code}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: {keep}\r\n\r\n", body.len())
                    .into_bytes();
            all.extend(body);
            s.write_all(&all)?;
        }
    }
}

/// Serves a folder until the program ends, and returns the port.
#[allow(dead_code, reason = "the command `look` uses it")]
pub fn serve(dir: PathBuf, port: u16) -> Result<u16, String> {
    Site::serve(dir, port).map(|s| s.port)
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%')
            .then(|| b.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(h) => {
                out.push(h);
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Finds a Chromium browser: `TS_CHROME`, then one installed by Playwright, then Chrome.
fn find() -> Result<PathBuf, String> {
    if let Some(p) = std::env::var_os("TS_CHROME") {
        return Ok(p.into());
    }
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let mut shells: Vec<(u32, PathBuf)> = Vec::new();
    for cache in [home.join("Library/Caches/ms-playwright"), home.join(".cache/ms-playwright")] {
        for e in fs::read_dir(cache).into_iter().flatten().flatten() {
            let Some(n) = e.file_name().to_str().and_then(|n| n.strip_prefix("chromium_headless_shell-")).and_then(|n| n.parse().ok())
            else {
                continue;
            };
            for d in fs::read_dir(e.path()).into_iter().flatten().flatten() {
                for f in ["chrome-headless-shell", "headless_shell"] {
                    if d.path().join(f).is_file() {
                        shells.push((n, d.path().join(f)));
                    }
                }
            }
        }
    }
    shells.sort();
    if let Some((_, p)) = shells.pop() {
        return Ok(p);
    }
    [
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/usr/bin/google-chrome",
        "/usr/bin/chromium",
        "/usr/bin/chromium-browser",
    ]
    .iter()
    .map(PathBuf::from)
    .find(|p| p.is_file())
    .ok_or_else(|| "no Chromium browser was found. Set TS_CHROME to the program.".into())
}

/// A browser with one page open.
pub struct Browser {
    child: Child,
    ws: WebSocket<TcpStream>,
    id: u64,
    session: String,
    context: Value,
    answers: HashMap<u64, Value>,
    events: VecDeque<Value>,
    home: PathBuf,
}

/// A request that a page made.
#[derive(Clone, Debug)]
pub struct Request {
    pub url: String,
    /// The same for all requests of one load of a page.
    pub load: String,
    pub cached: bool,
    /// The type the server gave.
    pub mime: String,
}

/// What pages did since the last look: their requests, and every error or warning.
#[derive(Clone, Debug, Default)]
pub struct Log {
    pub requests: Vec<Request>,
    pub lines: Vec<String>,
}

impl Browser {
    /// Starts a browser and opens an empty page in it.
    pub fn launch() -> Result<Browser, String> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let home = std::env::temp_dir().join(format!("ts-browser-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(&home).map_err(|e| e.to_string())?;
        let mut child = Command::new(find()?)
            .args([
                "--headless",
                "--remote-debugging-port=0",
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-extensions",
                "--disable-background-networking",
                "--disable-component-update",
                "--disable-sync",
                "--mute-audio",
                "--hide-scrollbars",
                "--autoplay-policy=user-gesture-required",
                "--use-fake-device-for-media-stream",
                "--use-fake-ui-for-media-stream",
                "--disable-background-timer-throttling",
                "--disable-renderer-backgrounding",
                "--disable-backgrounding-occluded-windows",
                // Otherwise the colours of a picture depend on the screen of this computer.
                "--force-color-profile=srgb",
            ])
            .arg(format!("--user-data-dir={}", home.display()))
            .arg("about:blank")
            .stderr(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .map_err(|e| format!("the browser did not start: {e}"))?;
        let err = child.stderr.take().ok_or("no browser output")?;
        let mut lines = BufReader::new(err);
        let mut addr = String::new();
        for _ in 0..200 {
            let mut l = String::new();
            if lines.read_line(&mut l).map_err(|e| e.to_string())? == 0 {
                break;
            }
            if let Some(u) = l.trim().strip_prefix("DevTools listening on ") {
                addr = u.to_string();
                break;
            }
        }
        // Keep reading, or the browser stops when the pipe is full.
        std::thread::spawn(move || {
            let mut rest = [0u8; 4096];
            while lines.read(&mut rest).is_ok_and(|n| n > 0) {}
        });
        let host = addr.strip_prefix("ws://").and_then(|a| a.split('/').next()).ok_or("the browser gave no address")?;
        let tcp = TcpStream::connect(host).map_err(|e| e.to_string())?;
        tcp.set_nodelay(true).map_err(|e| e.to_string())?;
        tcp.set_read_timeout(Some(Duration::from_secs(30))).map_err(|e| e.to_string())?;
        let (ws, _) = tungstenite::client(&addr, tcp).map_err(|e| e.to_string())?;
        let mut b = Browser {
            child,
            ws,
            id: 0,
            session: String::new(),
            context: Value::Null,
            answers: HashMap::new(),
            events: VecDeque::new(),
            home,
        };
        b.page()?;
        Ok(b)
    }

    /// Opens a new, empty page with its own storage. The page before it is closed.
    pub fn page(&mut self) -> Result<(), String> {
        self.session.clear();
        let old = std::mem::take(&mut self.context);
        if !old.is_null() {
            self.call("Target.disposeBrowserContext", json!({ "browserContextId": old }))?;
        }
        self.events.clear();
        self.answers.clear();
        self.context = self.call("Target.createBrowserContext", json!({}))?["browserContextId"].clone();
        // An applet may offer a file. Nothing may be written to the folder for downloads.
        self.call("Browser.setDownloadBehavior", json!({ "behavior": "deny", "browserContextId": self.context }))?;
        let t = self.call("Target.createTarget", json!({ "url": "about:blank", "browserContextId": self.context }))?["targetId"].clone();
        let s = self.call("Target.attachToTarget", json!({ "targetId": t, "flatten": true }))?;
        self.session = s["sessionId"].as_str().unwrap_or_default().to_string();
        for d in ["Page", "Runtime", "Network", "Log"] {
            self.call(&format!("{d}.enable"), json!({}))?;
        }
        // Without it an element can have the focus and still not look focused.
        self.call("Emulation.setFocusEmulationEnabled", json!({ "enabled": true })).map(|_| ())
    }

    /// Sends a command without waiting for its answer. [`Browser::answer`] waits for it.
    pub fn send(&mut self, method: &str, params: Value) -> Result<u64, String> {
        self.id += 1;
        let mut m = json!({ "id": self.id, "method": method, "params": params });
        if !self.session.is_empty() {
            m["sessionId"] = self.session.clone().into();
        }
        self.ws.send(Message::text(m.to_string())).map_err(|e| format!("{method}: {e}"))?;
        Ok(self.id)
    }

    /// Waits for the answer to a command.
    pub fn answer(&mut self, id: u64) -> Result<Value, String> {
        loop {
            if let Some(v) = self.answers.remove(&id) {
                return match v.get("error") {
                    Some(e) => Err(e["message"].as_str().unwrap_or("the browser refused a command").to_string()),
                    None => Ok(v["result"].clone()),
                };
            }
            match self.ws.read() {
                Ok(Message::Text(t)) => {
                    let v: Value = serde_json::from_str(&t).map_err(|e| e.to_string())?;
                    match v["id"].as_u64() {
                        Some(n) => drop(self.answers.insert(n, v)),
                        None => self.events.push_back(v),
                    }
                }
                Ok(_) => {}
                Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {
                    return Err("the page did not answer for 30 seconds".into());
                }
                Err(e) => return Err(format!("the browser stopped: {e}")),
            }
        }
    }

    /// Whether the browser still answers.
    pub fn alive(&mut self) -> bool {
        // The browser answers this one itself, also when the program of the page never ends.
        let page = std::mem::take(&mut self.session);
        let ok = matches!(self.child.try_wait(), Ok(None)) && self.call("Target.getTargets", json!({})).is_ok();
        self.session = page;
        ok
    }

    /// Sends a command and waits for its answer.
    pub fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let id = self.send(method, params)?;
        self.answer(id).map_err(|e| format!("{method}: {e}"))
    }

    /// Waits for the answers to several commands.
    pub fn all(&mut self, ids: Vec<u64>) -> Result<(), String> {
        ids.into_iter().try_for_each(|id| self.answer(id).map(|_| ()))
    }

    /// Evaluates JavaScript in the page and waits for a promise.
    pub fn eval(&mut self, js: &str) -> Result<Value, String> {
        let r = self.call("Runtime.evaluate", json!({ "expression": js, "awaitPromise": true, "returnByValue": true }))?;
        if let Some(e) = r.get("exceptionDetails") {
            let text = e["exception"]["description"].as_str().or(e["text"].as_str()).unwrap_or("error");
            return Err(format!("{text}\nin: {}", js.chars().take(300).collect::<String>()));
        }
        Ok(r["result"]["value"].clone())
    }

    /// Waits until an expression is true.
    pub fn until(&mut self, js: &str, ms: u64) -> Result<(), String> {
        let end = Instant::now() + Duration::from_millis(ms);
        loop {
            if self.eval(js)? == true {
                return Ok(());
            }
            if Instant::now() > end {
                return Err(format!("waited {ms} ms for: {}", js.chars().take(200).collect::<String>()));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Runs a script in every page from now on, before the page's own scripts.
    pub fn before(&mut self, js: &str) -> Result<(), String> {
        self.call("Page.addScriptToEvaluateOnNewDocument", json!({ "source": js })).map(|_| ())
    }

    pub fn open(&mut self, url: &str) -> Result<(), String> {
        let r = self.call("Page.navigate", json!({ "url": url }))?;
        match r["errorText"].as_str() {
            Some(e) => Err(format!("{url}: {e}")),
            None => Ok(()),
        }
    }

    pub fn size(&mut self, w: u32, h: u32, scale: f64, mobile: bool) -> Result<(), String> {
        self.call("Emulation.setDeviceMetricsOverride", json!({ "width": w, "height": h, "deviceScaleFactor": scale, "mobile": mobile }))?;
        let touch = if mobile { json!({ "enabled": true, "maxTouchPoints": 5 }) } else { json!({ "enabled": false }) };
        self.call("Emulation.setTouchEmulationEnabled", touch).map(|_| ())
    }

    pub fn media(&mut self, dark: bool, still: bool) -> Result<(), String> {
        let f = json!([
            { "name": "prefers-color-scheme", "value": if dark { "dark" } else { "light" } },
            { "name": "prefers-reduced-motion", "value": if still { "reduce" } else { "no-preference" } },
        ]);
        self.call("Emulation.setEmulatedMedia", json!({ "features": f })).map(|_| ())
    }

    /// Takes the network away from the page, or gives it back.
    pub fn offline(&mut self, yes: bool) -> Result<(), String> {
        let p = json!({ "offline": yes, "latency": 0, "downloadThroughput": -1, "uploadThroughput": -1 });
        self.call("Network.emulateNetworkConditions", p).map(|_| ())
    }

    /// Sends one mouse event: `mousePressed`, `mouseMoved` or `mouseReleased`. `held` says
    /// that the left button is down.
    pub fn send_mouse(&mut self, kind: &str, x: f64, y: f64, held: bool) -> Result<u64, String> {
        let moved = kind == "mouseMoved";
        let button = if moved && !held { "none" } else { "left" };
        self.send(
            "Input.dispatchMouseEvent",
            json!({ "type": kind, "x": x, "y": y, "button": button, "buttons": i32::from(held), "clickCount": i32::from(!moved) }),
        )
    }

    /// Sends one touch event: `touchStart`, `touchMove`, or `touchEnd` with no place.
    pub fn send_touch(&mut self, kind: &str, at: Option<(f64, f64)>) -> Result<u64, String> {
        let points: Vec<Value> = at.iter().map(|(x, y)| json!({ "x": x, "y": y })).collect();
        self.send("Input.dispatchTouchEvent", json!({ "type": kind, "touchPoints": points }))
    }

    /// Presses and lets go of a key, without waiting for the page.
    pub fn send_key(&mut self, key: &str, code: &str, shift: bool) -> Result<[u64; 2], String> {
        let vk = match key {
            "Enter" => 13,
            "Tab" => 9,
            "Escape" => 27,
            "Backspace" => 8,
            "Delete" => 46,
            " " => 32,
            "ArrowLeft" => 37,
            "ArrowUp" => 38,
            "ArrowRight" => 39,
            "ArrowDown" => 40,
            "Home" => 36,
            "End" => 35,
            k if k.chars().count() == 1 => k.chars().next().map_or(0, |c| c.to_ascii_uppercase() as u32),
            _ => 0,
        };
        let text = match key {
            "Enter" => "\r".to_string(),
            k if k.chars().count() == 1 => k.to_string(),
            _ => String::new(),
        };
        let code = if code.is_empty() && key.len() == 1 {
            match key.chars().next().unwrap_or(' ') {
                c if c.is_ascii_digit() => format!("Digit{c}"),
                c if c.is_ascii_alphabetic() => format!("Key{}", c.to_ascii_uppercase()),
                ' ' => "Space".into(),
                _ => String::new(),
            }
        } else if code.is_empty() {
            key.to_string()
        } else {
            code.to_string()
        };
        let m = if shift { 8 } else { 0 };
        let mut down = json!({ "type": if text.is_empty() { "rawKeyDown" } else { "keyDown" }, "key": key, "code": code, "windowsVirtualKeyCode": vk, "modifiers": m });
        if !text.is_empty() {
            down["text"] = text.into();
        }
        let up = json!({ "type": "keyUp", "key": key, "code": code, "windowsVirtualKeyCode": vk, "modifiers": m });
        Ok([self.send("Input.dispatchKeyEvent", down)?, self.send("Input.dispatchKeyEvent", up)?])
    }

    /// Presses and lets go of a key.
    pub fn key(&mut self, key: &str, code: &str, shift: bool) -> Result<(), String> {
        let ids = self.send_key(key, code, shift)?;
        self.all(ids.into())
    }

    /// Replaces the text of the focused field, as a learner would: the keys of the keyboard
    /// for Latin letters, and whole words from an input method for everything else.
    pub fn type_over(&mut self, text: &str) -> Result<(), String> {
        let a = json!({ "type": "rawKeyDown", "key": "a", "code": "KeyA", "windowsVirtualKeyCode": 65, "modifiers": 4, "commands": ["selectAll"] });
        self.call("Input.dispatchKeyEvent", a)?;
        self.call("Input.dispatchKeyEvent", json!({ "type": "keyUp", "key": "a", "code": "KeyA", "windowsVirtualKeyCode": 65, "modifiers": 4 }))?;
        if text.is_empty() {
            return self.key("Backspace", "", false);
        }
        let mut word = String::new();
        for c in text.chars().map(Some).chain([None]) {
            let plain = c.is_none_or(|c| c.is_ascii());
            if plain && !word.is_empty() {
                self.call("Input.insertText", json!({ "text": std::mem::take(&mut word) }))?;
            }
            match c {
                Some('\n') => self.key("Enter", "", false)?,
                Some(c) if plain => self.key(c.encode_utf8(&mut [0; 4]), "", false)?,
                Some(c) => word.push(c),
                None => {}
            }
        }
        Ok(())
    }

    /// A picture of the window, as PNG. `quick` gives a larger file sooner.
    pub fn picture(&mut self, quick: bool) -> Result<Vec<u8>, String> {
        let r = self.call("Page.captureScreenshot", json!({ "format": "png", "optimizeForSpeed": quick }))?;
        Ok(base64(r["data"].as_str().unwrap_or_default()))
    }

    /// Writes a picture of the window to a file.
    pub fn shot(&mut self, to: &Path) -> Result<(), String> {
        let png = self.picture(false)?;
        to.parent().map_or(Ok(()), fs::create_dir_all).and_then(|()| fs::write(to, png)).map_err(|e| format!("{}: {e}", to.display()))
    }

    /// Requests that have begun and not ended.
    pub fn open_requests(&self) -> usize {
        let count = |names: &[&str]| self.events.iter().filter(|e| e["method"].as_str().is_some_and(|m| names.contains(&m))).count();
        count(&["Network.requestWillBeSent"])
            .saturating_sub(count(&["Network.loadingFinished", "Network.loadingFailed"]))
            .saturating_sub(self.events.iter().filter(|e| e["params"].get("redirectResponse").is_some()).count())
    }

    /// What the pages did since the last call.
    pub fn log(&mut self) -> Log {
        let mut log = Log::default();
        let mut place: HashMap<String, usize> = HashMap::new();
        let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
        for e in self.events.drain(..) {
            let p = &e["params"];
            let at = place.get(p["requestId"].as_str().unwrap_or_default()).copied();
            match e["method"].as_str().unwrap_or_default() {
                "Network.requestWillBeSent" => {
                    place.insert(text(&p["requestId"]), log.requests.len());
                    let url = text(&p["request"]["url"]);
                    log.requests.push(Request { url, load: text(&p["loaderId"]), cached: false, mime: String::new() });
                }
                "Network.requestServedFromCache" => {
                    if let Some(i) = at {
                        log.requests[i].cached = true;
                    }
                }
                "Network.responseReceived" => {
                    if let Some(i) = at {
                        let r = &p["response"];
                        log.requests[i].cached |= r["fromDiskCache"] == true;
                        log.requests[i].mime = text(&r["mimeType"]);
                    }
                }
                "Runtime.exceptionThrown" => {
                    let d = &p["exceptionDetails"];
                    let all = d["exception"]["description"].as_str().or(d["text"].as_str()).unwrap_or("exception");
                    // The lines after the first are addresses inside the program.
                    log.lines.push(all.lines().next().unwrap_or_default().to_string());
                }
                "Runtime.consoleAPICalled" if matches!(p["type"].as_str(), Some("error" | "warning" | "assert")) => {
                    let args = p["args"].as_array().into_iter().flatten();
                    let t: Vec<String> =
                        args.map(|a| a["value"].as_str().map_or_else(|| text(&a["description"]), String::from)).collect();
                    log.lines.push(t.join(" "));
                }
                "Log.entryAdded" if matches!(p["entry"]["level"].as_str(), Some("error" | "warning")) => {
                    log.lines.push(format!("{} {}", text(&p["entry"]["text"]), text(&p["entry"]["url"])).trim().to_string());
                }
                "Inspector.targetCrashed" => log.lines.push("the page crashed".into()),
                _ => {}
            }
        }
        log
    }
}

/// Simple forms for scripts that do one thing after the other.
#[allow(dead_code, reason = "the command `look` uses them")]
impl Browser {
    /// Sends one mouse event and waits for it. The button is down until `mouseReleased`.
    pub fn mouse(&mut self, kind: &str, x: f64, y: f64) -> Result<(), String> {
        let id = self.send_mouse(kind, x, y, kind == "mousePressed")?;
        self.answer(id).map(|_| ())
    }
    /// Moves the mouse with the button down.
    pub fn drag_to(&mut self, x: f64, y: f64) -> Result<(), String> {
        let id = self.send_mouse("mouseMoved", x, y, true)?;
        self.answer(id).map(|_| ())
    }
    pub fn click(&mut self, x: f64, y: f64) -> Result<(), String> {
        ["mouseMoved", "mousePressed", "mouseReleased"].iter().try_for_each(|k| self.mouse(k, x, y))
    }
    /// Errors and warnings since the last call.
    pub fn errors(&mut self) -> Vec<String> {
        self.log().lines
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.home);
    }
}

pub fn base64(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    out
}
