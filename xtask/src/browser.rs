//! Drives a Chromium browser over the DevTools protocol, and serves `dist/` to it.

use serde_json::{Value, json};
use std::collections::VecDeque;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use tungstenite::{Message, WebSocket};

/// Serves a folder on a free port until the program ends.
pub fn serve(dir: PathBuf, port: u16) -> Result<u16, String> {
    let l = TcpListener::bind(("127.0.0.1", port)).map_err(|e| format!("port {port}: {e}"))?;
    let port = l.local_addr().map_err(|e| e.to_string())?.port();
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let dir = dir.clone();
            std::thread::spawn(move || {
                let _ = answer(s, &dir);
            });
        }
    });
    Ok(port)
}

fn answer(mut s: TcpStream, dir: &Path) -> std::io::Result<()> {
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
        let path = first.split(' ').nth(1).unwrap_or("/").split('?').next().unwrap_or("/");
        let path = decode(path);
        let mut file = dir.join(path.trim_start_matches('/'));
        if path.contains("..") {
            file = dir.join("none");
        }
        if file.is_dir() {
            file = file.join("index.html");
        }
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
        let (code, body) = match fs::read(&file) {
            Ok(b) => ("200 OK", b),
            Err(_) => ("404 Not Found", b"not found".to_vec()),
        };
        write!(s, "HTTP/1.1 {code}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: max-age=600\r\n\r\n", body.len())?;
        s.write_all(&body)?;
        s.flush()?;
    }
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

pub struct Browser {
    child: Child,
    ws: WebSocket<TcpStream>,
    id: u64,
    session: String,
    /// Events that have arrived and nobody has taken yet.
    pub events: VecDeque<Value>,
    home: PathBuf,
}

impl Browser {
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
        let (ws, _) = tungstenite::client(&addr, tcp).map_err(|e| e.to_string())?;
        let mut b = Browser { child, ws, id: 0, session: String::new(), events: VecDeque::new(), home };
        b.page()?;
        Ok(b)
    }

    /// Opens a new, empty page with its own storage and makes it the current one.
    pub fn page(&mut self) -> Result<(), String> {
        self.session.clear();
        self.events.clear();
        let cx = self.call("Target.createBrowserContext", json!({}))?["browserContextId"].clone();
        let t = self.call("Target.createTarget", json!({ "url": "about:blank", "browserContextId": cx }))?["targetId"].clone();
        let s = self.call("Target.attachToTarget", json!({ "targetId": t, "flatten": true }))?;
        self.session = s["sessionId"].as_str().unwrap_or_default().to_string();
        for d in ["Page", "Runtime", "Network", "Log"] {
            self.call(&format!("{d}.enable"), json!({}))?;
        }
        Ok(())
    }

    /// Sends a command and waits for its answer.
    pub fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.id += 1;
        let id = self.id;
        let mut m = json!({ "id": id, "method": method, "params": params });
        if !self.session.is_empty() {
            m["sessionId"] = self.session.clone().into();
        }
        self.ws.send(Message::text(m.to_string())).map_err(|e| format!("{method}: {e}"))?;
        let _ = self.ws.get_ref().set_read_timeout(Some(Duration::from_secs(90)));
        loop {
            let v = self.read().map_err(|e| format!("{method}: {e}"))?;
            if v["id"] == id {
                return match v.get("error") {
                    Some(e) => Err(format!("{method}: {}", e["message"].as_str().unwrap_or("failed"))),
                    None => Ok(v["result"].clone()),
                };
            }
            if v.get("method").is_some() {
                self.events.push_back(v);
            }
        }
    }

    fn read(&mut self) -> Result<Value, String> {
        loop {
            match self.ws.read() {
                Ok(Message::Text(t)) => return serde_json::from_str(&t).map_err(|e| e.to_string()),
                Ok(_) => {}
                Err(e) => return Err(e.to_string()),
            }
        }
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
            let v = self.eval(js)?;
            if v == true {
                return Ok(());
            }
            if Instant::now() > end {
                return Err(format!("waited {ms} ms for: {}", js.chars().take(200).collect::<String>()));
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }

    pub fn open(&mut self, url: &str) -> Result<(), String> {
        let r = self.call("Page.navigate", json!({ "url": url }))?;
        match r["errorText"].as_str() {
            Some(e) => Err(format!("{url}: {e}")),
            None => Ok(()),
        }
    }

    pub fn size(&mut self, w: u32, h: u32, scale: f64, mobile: bool) -> Result<(), String> {
        self.call("Emulation.setDeviceMetricsOverride", json!({ "width": w, "height": h, "deviceScaleFactor": scale, "mobile": mobile }))
            .map(|_| ())
    }

    pub fn media(&mut self, dark: bool, still: bool) -> Result<(), String> {
        let f = json!([
            { "name": "prefers-color-scheme", "value": if dark { "dark" } else { "light" } },
            { "name": "prefers-reduced-motion", "value": if still { "reduce" } else { "no-preference" } },
        ]);
        self.call("Emulation.setEmulatedMedia", json!({ "features": f })).map(|_| ())
    }

    pub fn mouse(&mut self, kind: &str, x: f64, y: f64) -> Result<(), String> {
        let down = kind != "mouseMoved";
        let p = json!({ "type": kind, "x": x, "y": y, "button": if down { "left" } else { "none" }, "buttons": i32::from(kind != "mouseReleased"), "clickCount": i32::from(down) });
        self.call("Input.dispatchMouseEvent", p).map(|_| ())
    }
    /// Moves with the button held down.
    pub fn drag_to(&mut self, x: f64, y: f64) -> Result<(), String> {
        self.call("Input.dispatchMouseEvent", json!({ "type": "mouseMoved", "x": x, "y": y, "button": "left", "buttons": 1 })).map(|_| ())
    }
    pub fn click(&mut self, x: f64, y: f64) -> Result<(), String> {
        self.call("Input.dispatchMouseEvent", json!({ "type": "mouseMoved", "x": x, "y": y, "button": "none", "buttons": 0 }))?;
        self.mouse("mousePressed", x, y)?;
        self.mouse("mouseReleased", x, y)
    }

    pub fn key(&mut self, key: &str, code: &str, shift: bool) -> Result<(), String> {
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
            k => k.chars().next().map_or(0, |c| c.to_ascii_uppercase() as u32),
        };
        let text = match key {
            "Enter" => "\r".to_string(),
            k if k.chars().count() == 1 => k.to_string(),
            _ => String::new(),
        };
        let code = if code.is_empty() && key.len() == 1 && key.is_ascii() {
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
        self.call("Input.dispatchKeyEvent", down)?;
        self.call(
            "Input.dispatchKeyEvent",
            json!({ "type": "keyUp", "key": key, "code": code, "windowsVirtualKeyCode": vk, "modifiers": m }),
        )
        .map(|_| ())
    }

    pub fn shot(&mut self, to: &Path) -> Result<(), String> {
        let r = self.call("Page.captureScreenshot", json!({ "format": "png" }))?;
        let b = base64(r["data"].as_str().unwrap_or_default());
        if let Some(d) = to.parent() {
            fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        fs::write(to, b).map_err(|e| format!("{}: {e}", to.display()))
    }

    /// Errors that the page has reported since the last call.
    pub fn errors(&mut self) -> Vec<String> {
        let mut out = Vec::new();
        self.events.retain(|e| {
            let p = &e["params"];
            match e["method"].as_str().unwrap_or_default() {
                "Runtime.exceptionThrown" => {
                    let d = &p["exceptionDetails"];
                    out.push(d["exception"]["description"].as_str().or(d["text"].as_str()).unwrap_or("exception").to_string());
                    false
                }
                "Runtime.consoleAPICalled" if p["type"] == "error" || p["type"] == "assert" => {
                    let t: Vec<String> = p["args"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|a| a["value"].as_str().map_or_else(|| a["description"].as_str().unwrap_or_default().into(), String::from))
                        .collect();
                    out.push(t.join(" "));
                    false
                }
                "Log.entryAdded" if p["entry"]["level"] == "error" => {
                    out.push(format!(
                        "{} {}",
                        p["entry"]["text"].as_str().unwrap_or_default(),
                        p["entry"]["url"].as_str().unwrap_or_default()
                    ));
                    false
                }
                _ => true,
            }
        });
        out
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
