//! Puts an applet into pages of other people: pages with loud styles, frames, two applets on
//! one page, and settings that cannot work.

use super::Report;
use super::page::{Page, View, config_child};
use super::play::{End, Hand, Play, Way};
use crate::browser::{Browser, Site};
use serde_json::{Value, json};

/// What a page may do to its own text and controls. None of it may reach into an applet.
const LOUD: &str = r#"
body { font: italic 700 23px/2.3 "Courier New", monospace; color: rgb(200, 0, 120); background: rgb(255, 250, 200); text-align: right; letter-spacing: 3px; }
button, .btn { background: rgb(255, 0, 255); color: rgb(255, 255, 0); border: 9px dotted rgb(0, 0, 255); border-radius: 0; font-size: 40px; padding: 30px; min-height: 120px; }
h1 { font-size: 90px; color: rgb(255, 0, 0); margin: 60px; }
p { font-size: 50px; color: rgb(0, 170, 0); margin: 50px; }
.card { background: rgb(0, 0, 0); color: rgb(255, 255, 255); padding: 70px; transform: rotate(3deg); }
"#;

/// Properties that elements take over from the page around them, also in a shadow root.
const INHERITED: &str = r#"
body { text-transform: uppercase; word-spacing: 9px; text-indent: 40px; white-space: pre; text-shadow: rgb(0, 255, 0) 2px 2px 0px; word-break: break-all; }
"#;

/// Compares the styles of elements, and notes the page as it was before the applet started.
const STYLES: &str = r#"(() => {
const C = window.__c, read = e => { const s = getComputedStyle(e), o = {}; for (const k of s) o[k] = s.getPropertyValue(k); return o; };
const differ = (a, b, skip) => Object.keys(a).filter(k => a[k] !== b[k] && !skip?.test(k)).map(k => `${k} is ${b[k]} instead of ${a[k]}`);
const tell = (e, l) => `${C.desc(e)}: ${l.slice(0, 3).join(', ')}${l.length > 3 ? ` and ${l.length - 3} more` : ''}`;
C.outer = () => new Map([...document.querySelectorAll('*')].filter(e => e !== C.host() && !C.host()?.contains(e)).map(e => [e, read(e)]));
document.addEventListener('readystatechange', () => {
  if (document.readyState == 'interactive') C.first = {styles: C.outer(), html: document.documentElement.cloneNode().outerHTML, body: document.body.cloneNode().outerHTML, sheets: document.adoptedStyleSheets.length};
});
C.changed = () => {
  const a = C.first, now = C.outer(), out = [];
  for (const [e, s] of now) {
    if (!a.styles.has(e)) { out.push(`the applet added ${C.desc(e)} to the page`); continue; }
    // The applet takes room, so what is around it becomes higher.
    const l = differ(a.styles.get(e), s, e.contains(C.host()) ? /^(height|block-size|perspective-origin|transform-origin)$/ : null);
    if (l.length) out.push(tell(e, l));
  }
  for (const e of a.styles.keys()) if (!now.has(e)) out.push(`the applet removed ${C.desc(e)}`);
  if (a.html != document.documentElement.cloneNode().outerHTML || a.body != document.body.cloneNode().outerHTML) out.push('the applet changed the attributes of html or body');
  if (a.sheets != document.adoptedStyleSheets.length) out.push('the applet added a style sheet to the page');
  return out;
};
// The applet's elements in this window against those of the first frame.
C.against = other => {
  const all = c => [...c.root().querySelectorAll('.ts, .ts *')], a = all(other), b = all(C), out = [];
  if (a.length != b.length) return [`there are ${b.length} elements instead of ${a.length}`];
  a.forEach((e, i) => { const l = differ(read(e), read(b[i])); if (l.length) out.push(tell(b[i], l)); });
  return out;
};
})()"#;

/// A page of somebody else with the applet in it.
fn host_page(play: &Play, style: &str, inside: &str, script: &str) -> String {
    // The loader is the only script of a normal page, with the address `index.html` uses.
    let loader = play.page.lines().find(|l| l.starts_with("<script type=\"module\"")).unwrap_or_default();
    format!(
        r#"<!doctype html>
<html lang="en">
<head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>A page</title><link rel="icon" href="data:,">
<style>{style}</style></head>
<body>
<h1>A heading</h1><p>Some text with a <button class="btn">Button</button></p><div class="card">A card</div>
<div style="width: 700px">{inside}</div>
<p class="btn">After the applet</p>
{script}{loader}
</body>
</html>
"#
    )
}

struct Test<'a, 'b> {
    p: Page<'b>,
    site: &'a Site,
    play: &'a Play,
    out: Report,
}

/// All checks of this group.
pub fn embed(b: &mut Browser, site: &Site, play: &Play) -> Result<Report, String> {
    let p = Page::new(b, &play.applet, View::new(1024, 768))?;
    p.b.before(STYLES)?;
    let mut t = Test { p, site, play, out: Report::default() };
    t.styles()?;
    t.property()?;
    t.frame()?;
    t.two()?;
    // The log before this point is judged with the others. The next pages fail on purpose.
    let log = t.p.b.log();
    t.out.log.requests.extend(log.requests);
    t.out.log.lines.extend(log.lines);
    t.faults()?;
    Ok(t.out)
}

impl Test<'_, '_> {
    fn tag(&self, id: &str, config: &str) -> String {
        format!("<tsumugu-applet-{0} id=\"{id}\">{config}</tsumugu-applet-{0}>", self.play.applet)
    }
    fn put(&self, name: &str, html: String) -> String {
        let path = format!("/{}/check-{name}.html", self.play.applet);
        self.site.put(&path, html);
        self.site.url(&path)
    }
    fn list(&mut self, js: &str) -> Result<Vec<String>, String> {
        Ok(self.p.ask(js)?.as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect())
    }
    /// Passes when the list of problems is empty.
    fn judge(&mut self, check: &'static str, good: &str, bad: &[String]) {
        match bad {
            [] => self.out.pass("embed", check, good),
            [one] => self.out.fail("embed", check, one.clone()),
            [one, rest @ ..] => self.out.fail("embed", check, format!("{one}; and {} more like it", rest.len())),
        }
    }

    /// The same applet in a plain page, in a loud one, and in one with inherited styles.
    fn styles(&mut self) -> Result<(), String> {
        let inside = self.tag("one", &config_child(&self.play.config(&[])));
        for (name, style) in [("plain", ""), ("loud", LOUD), ("inherited", INHERITED)] {
            self.put(name, host_page(self.play, style, &inside, ""));
        }
        let frame = |n: &str| format!("<iframe src=\"check-{n}.html\" style=\"width:1000px;height:700px\"></iframe>");
        let all = ["plain", "loud", "inherited"].map(frame).concat();
        let url = self.put("frames", format!("<!doctype html><title>Frames</title><link rel=\"icon\" href=\"data:,\">{all}"));
        self.p.b.open(&url)?;
        let up = "frames.length==3&&[0,1,2].every(i=>frames[i].__c?.count('ready')>0)";
        if self.p.b.until(up, 8000).is_err() {
            let why = self.p.text("[0,1,2].map(i=>frames[i]).map(f=>!f.__c?.host()?.shadowRoot?'the element was not set up':`data-state is \"${f.__c.host().dataset.state}\"`).join('; ')")?;
            self.out.fail("embed", "ready", format!("the applet is not ready after 8 seconds in a page of somebody else: {why}"));
            return Ok(());
        }
        self.p.ask("Promise.all([0,1,2].map(i=>frames[i]).map(f=>f.document.fonts.ready.then(()=>f.__c.frame()))).then(()=>1)")?;
        self.p.ask("([0,1,2].map(i=>frames[i]).forEach(f=>f.__c.root().getAnimations().forEach(a=>{try{a.finish()}catch{}})),1)")?;
        self.out.pass("embed", "upgrade", "the element is set up from the loader alone");

        let e = self.p.ask("frames[1].__c.ev.filter(e=>e.type=='applet:ready')")?;
        let n = e.as_array().map_or(0, Vec::len);
        let mut bad = vec![];
        if n != 1 {
            bad.push(format!("applet:ready came {n} times to the document instead of once"));
        }
        if e[0]["composed"] != true || e[0]["bubbles"] != true {
            bad.push(format!("applet:ready has bubbles {} and composed {}, and both must be true", e[0]["bubbles"], e[0]["composed"]));
        }
        if e[0]["detail"]["applet"] != self.play.applet.as_str() {
            bad.push(format!("applet:ready names the applet {}", e[0]["detail"]["applet"]));
        }
        self.judge("ready", "applet:ready comes once to the document, with composed true", &bad);

        let log = self.p.b.log();
        let wasm: Vec<_> = log.requests.iter().filter(|r| r.url.contains(".wasm")).collect();
        let bad: Vec<String> =
            wasm.iter().filter(|r| r.mime != "application/wasm").map(|r| format!("the .wasm file came with the type \"{}\"", r.mime)).collect();
        if wasm.is_empty() {
            self.out.fail("embed", "wasm type", "no .wasm file was asked for");
        } else {
            self.judge("wasm type", "the .wasm file comes as application/wasm", &bad);
        }
        self.out.log = log;

        let bad = self.list("frames[1].__c.against(frames[0].__c)")?;
        self.judge("styles in", "loud styles of the page do not reach the applet", &bad);
        let bad = self.list("frames[2].__c.against(frames[0].__c)")?;
        self.judge("inherited styles", "inherited styles of the page do not reach the applet", &bad);
        let bad = self.list("frames[1].__c.changed()")?;
        self.judge("styles out", "the applet changes nothing outside its element", &bad);
        Ok(())
    }

    /// Settings given with the JavaScript property `config`.
    fn property(&mut self) -> Result<(), String> {
        let dark = self.play.config(&[("theme", "dark".into())]);
        let script = format!("<script>document.getElementById('one').config={}</script>\n", dark.to_string().replace("</", "<\\/"));
        let url = self.put("property", host_page(self.play, "", &self.tag("one", ""), &script));
        self.p.b.open(&url)?;
        let theme = |id: &str, t: &str| format!("document.getElementById('{id}')?.dataset.theme=='{t}'&&__c.ev.some(e=>e.id=='{id}'&&e.type=='applet:ready')");
        let mut bad = vec![];
        if self.p.b.until(&theme("one", "dark"), 8000).is_err() {
            bad.push("config set before the loader ran has no effect: theme \"dark\" was asked for".to_string());
        }
        let tag = format!("tsumugu-applet-{}", self.play.applet);
        self.p.ask(&format!("(e=>(e.id='two',e.config={dark},document.body.append(e),1))(document.createElement('{tag}'))"))?;
        if self.p.b.until(&theme("two", "dark"), 8000).is_err() {
            bad.push("config set on an element made by a script has no effect: theme \"dark\" was asked for".to_string());
        }
        let light = self.play.config(&[("theme", "light".into())]);
        self.p.ask(&format!("(document.getElementById('two').config={light},1)"))?;
        if self.p.b.until(&theme("two", "light"), 8000).is_err() {
            bad.push("config set on a running applet has no effect: theme \"light\" was asked for".to_string());
        }
        self.judge("config property", "the property config works before, while and after the applet starts", &bad);
        Ok(())
    }

    /// The steps that are repeated here: up to the first result, and not many.
    fn part(&self) -> std::ops::Range<usize> {
        0..self.play.first_result().min(20)
    }

    /// The applet's own page inside a frame of another page.
    fn frame(&mut self) -> Result<(), String> {
        let frame = "<!doctype html><title>A page</title><link rel=\"icon\" href=\"data:,\"><iframe src=\"./\" allow=\"microphone; camera; autoplay\" style=\"position:fixed;inset:0;width:100%;height:100%;border:0\"></iframe>";
        let url = self.put("frame", frame.to_string());
        self.p.b.open(&url)?;
        let posts = |k: &str, n: usize| format!("__c.posts.filter(m=>m?.type=='applet:{k}').length>={n}");
        if self.p.b.until(&posts("ready", 1), 8000).is_err() {
            self.out.fail("embed", "frame", "no message {type: \"applet:ready\"} came out of the frame within 8 seconds");
            return Ok(());
        }
        let dark = self.play.config(&[("theme", "dark".into())]);
        self.p.ask(&format!("(frames[0].postMessage({{type:'tsumugu:config',config:{dark}}},'*'),1)"))?;
        let ok = format!("frames[0].__c.host().dataset.theme=='dark'&&{}", posts("ready", 2));
        if self.p.b.until(&ok, 8000).is_err() {
            self.out.fail("embed", "config message", "the message \"tsumugu:config\" has no effect in a frame: theme \"dark\" was asked for");
            return Ok(());
        }
        self.out.pass("embed", "config message", "the message \"tsumugu:config\" sets up the applet in a frame");
        self.p.helper = "frames[0].__c";
        self.p.settle()?;
        let end = self.p.play(self.play, Way::new(Hand::Mouse), self.part(), &mut |_, _| Ok(()));
        let inside = self.p.ask("C.ev.map(e=>({type:e.type,detail:e.detail}))")?;
        self.p.helper = "window.__c";
        self.p.ask("C.frame().then(()=>1)")?;
        let posted = self.p.ask("C.posts.filter(m=>String(m?.type).startsWith('applet:'))")?;
        let count = inside.as_array().map_or(0, Vec::len);
        if let End::Fail(why) = end {
            self.out.fail("embed", "frame", format!("inside a frame: {why}"));
        } else if inside != posted {
            let lost = inside.as_array().into_iter().flatten().zip(posted.as_array().into_iter().flatten()).find(|(a, b)| a != b);
            let n = posted.as_array().map_or(0, Vec::len);
            let what = lost.map_or_else(|| format!("{count} events and {n} messages"), |(a, b)| format!("the event {a} came as {b}"));
            self.out.fail("embed", "frame", format!("the messages to the page around a frame are not the events of the applet: {what}"));
        } else {
            self.out.pass("embed", "frame", format!("all {count} events inside a frame come out as messages with type and detail"));
        }
        Ok(())
    }

    /// Two applets on one page: playing one leaves the other as it is.
    fn two(&mut self) -> Result<(), String> {
        let one = |id: &str| self.tag(id, &config_child(&self.play.config(&[("learnerId", id.into())])));
        let url = self.put("two", host_page(self.play, "", &format!("{}{}", one("one"), one("two")), ""));
        self.p.b.open(&url)?;
        if self.p.b.until("['one','two'].every(i=>__c.ev.some(e=>e.id==i&&e.type=='applet:ready'))", 8000).is_err() {
            self.out.fail("embed", "two applets", "two applets on one page are not both ready after 8 seconds");
            return Ok(());
        }
        let mut bad = vec![];
        for (me, other) in [("one", "two"), ("two", "one")] {
            self.p.ask(&format!("(C.sel='#{me}',C.seen=[C.state()],1)"))?;
            self.p.settle()?;
            let look = format!("(e=>[e.shadowRoot.querySelector('.ts').innerHTML,e.dataset.state,C.ev.filter(v=>v.id=='{other}').length])(document.getElementById('{other}'))");
            let before = self.p.ask(&look)?;
            if let End::Fail(why) = self.p.play(self.play, Way::new(Hand::Mouse), self.part(), &mut |_, _| Ok(())) {
                bad.push(format!("with two applets on the page, in the one called {me}: {why}"));
                break;
            }
            let after = self.p.ask(&look)?;
            if before != after {
                let what = if before[0] != after[0] { "screen" } else { "state or number of events" };
                bad.push(format!("playing one applet changed the {what} of the other one on the page"));
            }
        }
        self.judge("two applets", "two applets on one page do not disturb each other", &bad);
        Ok(())
    }

    /// Addresses and settings that cannot work.
    fn faults(&mut self) -> Result<(), String> {
        let pack = config_child(&self.play.config(&[("packs", json!({ "lexicon": "/packs/not-there.json" }))]));
        let value = config_child(&self.play.config(&[("locale", "xx".into())]));
        let broken = "<script type=\"application/json\">{\"seed\": }</script>".to_string();
        for (name, what, config, code) in [
            ("bad pack", "a pack address that leads nowhere", pack, "missing-pack"),
            ("bad config", "a locale that does not exist", value, "bad-config"),
            ("bad JSON", "a configuration that is not JSON", broken, "bad-config"),
        ] {
            let url = self.put("fault", host_page(self.play, LOUD, &self.tag("one", &config), ""));
            self.p.b.open(&url)?;
            if self.p.b.until("!!window.__c&&__c.count('error')>0&&!!__c.root().querySelector('[role=alert]')", 8000).is_err() {
                let state = self.p.text("C.host()?.dataset.state??''")?;
                self.out.fail("embed", name, format!("{what} gives no applet:error with an error screen within 8 seconds: data-state is \"{state}\""));
                continue;
            }
            // Long enough for a second message to show up.
            self.p.ask("C.pause(250)")?;
            let codes = self.p.ask("C.ev.filter(e=>e.type=='applet:error').map(e=>e.detail.code)")?;
            let seen = self.p.ask("(e=>[C.shown(e),e.innerText.trim(),C.host().dataset.state,C.count('ready')])(C.root().querySelector('[role=alert]'))")?;
            let mut bad = vec![];
            if codes != json!([code]) {
                bad.push(format!("{what} gives applet:error with {codes}, and exactly one \"{code}\" is needed"));
            }
            if seen[0] != true || seen[1].as_str().is_none_or(|t| t.chars().count() < 20) {
                bad.push(format!("{what} gives an error screen without readable text: {}", seen[1]));
            }
            if seen[2] != "error" || seen[3] != 0 {
                bad.push(format!("{what}: data-state is {} and applet:ready came {} times, and \"error\" and 0 are needed", seen[2], seen[3]));
            }
            self.judge(name, &format!("{what} gives a readable error screen and one applet:error \"{code}\""), &bad);
        }
        Ok(())
    }
}
