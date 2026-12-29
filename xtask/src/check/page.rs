use super::play::Play;
use crate::browser::{Browser, Site};
use serde_json::{Value, json};

const START: u64 = 1_797_472_800_000;

const HELP: &str = r#"(() => {
const C = window.__c = {sel: 'TAG', ev: [], seen: [['', 0, 0]], wake: [], posts: [], loops: 0, clicks: 0, prints: 0};
const real = performance.now.bind(performance), later = setTimeout.bind(window), raf = requestAnimationFrame.bind(window);

// What the applet says and which states it passes through.
C.host = () => document.querySelector(C.sel);
C.root = () => C.host().shadowRoot;
C.count = k => C.ev.filter(e => e.type == 'applet:' + k && (C.sel[0] != '#' || '#' + e.id == C.sel)).length;
C.state = () => [C.host()?.dataset.state ?? '', C.count('result'), C.count('complete')];
C.note = () => {
  const s = C.state();
  if (s + '' != C.seen.at(-1) + '') C.seen.push(s);
  for (const f of C.wake.splice(0)) f();
};
for (const k of ['ready', 'result', 'complete', 'error']) document.addEventListener('applet:' + k, e => {
  C.ev.push({type: e.type, detail: e.detail, bubbles: e.bubbles, composed: e.composed, id: e.target.id});
  C.note();
});
new MutationObserver(C.note).observe(document, {subtree: true, childList: true, attributes: true, attributeFilter: ['data-state']});
addEventListener('message', e => C.posts.push(e.data));
addEventListener('click', () => C.clicks++, true);
window.requestAnimationFrame = f => (C.loops++, raf(f));
C.frame = () => new Promise(ok => raf(() => later(ok)));
// A result of another applet, as it comes from another tab.
C.other = r => {
  const k = 'tsumugu:' + r.learnerId + ':shared-log-';
  const at = Object.keys(localStorage).filter(x => x.startsWith(k)).sort().pop() || k + '0001', old = localStorage.getItem(at);
  localStorage.setItem(at, (old ? old + '\n' : '') + JSON.stringify(r));
  dispatchEvent(new StorageEvent('storage', {key: at}));
};
C.pause = ms => new Promise(ok => later(ok, ms));
C.until = async (f, ms) => {
  for (const end = real() + ms; !f(); await C.frame()) if (real() > end) return false;
  return true;
};
C.want = async (list, from, ms) => {
  const end = real() + ms, ok = s => list.includes(s + '');
  await C.frame();
  for (;;) {
    if (ok(C.seen.at(-1)) || C.seen.slice(from + 1).some(ok)) return null;
    const left = end - real();
    if (left <= 0) return C.seen.at(-1);
    await new Promise(go => { C.wake.push(go); later(go, left); });
  }
};
C.sig = () => {
  let h = 0;
  const s = C.root().querySelector('.ts').innerHTML;
  for (let i = 0; i < s.length; i++) h = h * 31 + s.charCodeAt(i) | 0;
  return h;
};
// What is drawn on the canvases, as a number.
const small = document.createElement('canvas').getContext('2d', {willReadFrequently: true});
C.ink = () => {
  let h = 0;
  for (const c of C.root().querySelectorAll('.ts canvas')) if (c.width && c.height) {
    small.clearRect(0, 0, 64, 64);
    small.drawImage(c, 0, 0, 64, 64);
    for (const v of small.getImageData(0, 0, 64, 64).data) h = h * 31 + v | 0;
  }
  return h;
};
C.mark = all => (C.note(), [C.seen.length - 1, all ? [C.sig(), C.ink()] : null]);

// Sounds that play now. A screen changes by itself when one ends.
const play = HTMLMediaElement.prototype.play, sounds = new Set;
HTMLMediaElement.prototype.play = function () {
  sounds.add(this);
  for (const k of ['ended', 'pause', 'error']) this.addEventListener(k, () => sounds.delete(this), {once: true});
  const started = play.call(this);
  started?.catch(() => sounds.delete(this));
  return started;
};
const start = AudioBufferSourceNode.prototype.start, mixers = new Set;
AudioBufferSourceNode.prototype.start = function (...a) {
  sounds.add(this);
  mixers.add(this.context);
  this.addEventListener('ended', () => sounds.delete(this), {once: true});
  // A sound that starts while another one plays leaves the state as it is, and still counts as an answer.
  C.seen.push(C.state());
  return start.apply(this, a);
};
// The clock of the page stands still or runs, and the sounds with it.
C.halt = async yes => {
  C.rate(yes ? 0 : 1);
  if (yes) C.held = [...mixers].filter(m => m.state == 'running' || m.state != 'closed' && sounds.size);
  await Promise.race([C.pause(500), Promise.all((C.held || []).map(m => yes ? m.suspend() : m.resume()))]);
  // A sound that ended just before still reports it.
  if (yes && C.held.length) await C.pause(80).then(C.frame);
  return 1;
};
C.quietly = async host => {
  const read = () => host.shadowRoot.querySelector('.ts').innerHTML;
  for (let last = read(), same = 0, i = 0; same < 12 && i < 200; i++) {
    await C.pause(50);
    const now = read();
    same = now == last && !sounds.size ? same + 1 : 0;
    last = now;
  }
  return 1;
};

// Finding elements.
const flat = s => s.replace(/\s+/g, '');
const text = n => n.nodeType == 3 ? n.data : n.nodeType != 1 || n.getAttribute('aria-hidden') == 'true' ? '' : [...n.childNodes].map(text).join(' ');
C.name = e => (e.getAttribute('aria-label') ?? text(e)).replace(/\s+/g, ' ').trim() || e.getAttribute('title') || '';
C.desc = e => {
  if (e?.nodeType != 1) return 'nothing';
  const n = C.name(e), c = (e.getAttribute('class') || '').trim().split(/\s+/).join('.');
  return (n ? `"${n.length > 40 ? n.slice(0, 40) + '…' : n}" ` : '') + '<' + e.localName + (e.id ? '#' + e.id : c ? '.' + c : '') + '>';
};
C.top = () => C.root().querySelector('.ts').firstChild;
C.at = p => p.reduce((n, i) => n && n.childNodes[i], C.top());
C.shown = e => e.getClientRects().length > 0 && getComputedStyle(e).visibility == 'visible';
C.off = e => !!e.disabled || e.getAttribute('aria-disabled') == 'true';
C.CONTROLS = 'button,input,select,textarea,a[href],summary,[role=button],[data-drag]';
C.find = (p, name, how) => {
  const named = how == 'id' && C.root().getElementById(name), e = p && C.at(p);
  if (named) return named;
  const same = e => how == 'part' ? flat(C.name(e)).includes(flat(name)) : flat(C.name(e)) == flat(name);
  if (e?.nodeType == 1 && (how == 'id' || same(e))) return e;
  const l = [...C.root().querySelectorAll(C.CONTROLS)].filter(e => name && same(e) && C.shown(e));
  return l.length == 1 ? l[0] : null;
};
C.get = async (p, name, how, ms) => {
  const end = real() + ms;
  for (;;) {
    const e = C.find(p, name, how);
    if (e && !C.off(e) && C.shown(e)) { C.el = e; return null; }
    if (real() > end) {
      if (e) return `${C.desc(e)} is ${C.off(e) ? 'disabled' : 'not visible'}`;
      const a = p && C.at(p);
      return `no control has the name "${name}" (${a?.nodeType == 1 ? C.desc(a) + ' is in its place' : 'its place is empty'})`;
    }
    await C.frame();
  }
};
C.hot = k => {
  const r = C.root(), top = r.querySelector('[data-layer]') || r;
  const hit = [...top.querySelectorAll('[data-hotkey]')].find(e => e.dataset.hotkey.toLowerCase() == k.toLowerCase() && !C.off(e) && C.shown(e));
  C.el = hit || k == 'Escape' && (r.querySelector('[data-layer] button[aria-label=Close]') || r.querySelector('[data-drag][aria-pressed=true]'));
  return !!C.el;
};

// Goes on in any exercise: 1 when a field was filled, 2 to draw a stroke on C.el, 3 to press C.el, 0 when nothing is left.
C.onward = n => {
  const r = C.root(), top = r.querySelector('[data-layer]') || r.getElementById('ts-stage');
  const on = s => [...top.querySelectorAll(s)].filter(e => !C.off(e) && C.shown(e));
  const field = on('input,textarea').find(e => !/checkbox|radio|range|file/.test(e.type) && !e.value);
  if (field) {
    field.value = 'ma3';
    field.dispatchEvent(new InputEvent('input', {bubbles: true, composed: true}));
    return 1;
  }
  const rest = on('button').filter(e => !e.matches('.go,.speaker,[data-word]')), pad = on('canvas[tabindex]')[0];
  const e = on('.go')[0] || (pad && n % 3 ? null : rest[n % rest.length]);
  C.el = e || pad;
  return e ? 3 : pad ? 2 : 0;
};

// Places for the pointer.
C.aim = e => {
  let by;
  const see = () => {
    for (const r of e.getClientRects()) {
      const x = r.x + r.width / 2, y = r.y + r.height / 2;
      if (x < 0 || y < 0 || x >= innerWidth || y >= innerHeight) continue;
      const h = e.getRootNode().elementFromPoint(x, y);
      if (h && (e.contains(h) || h.closest('label')?.contains(e))) return [x, y];
      by = h;
    }
    return null;
  };
  let s = see();
  for (const block of ['center', 'end', 'start']) {
    if (s) break;
    e.scrollIntoView({block, inline: 'nearest', behavior: 'instant'});
    s = see();
  }
  return s || C.desc(by);
};
C.still = async () => {
  const busy = a => a.playState == 'running' && a.effect?.getTiming().iterations != 1 / 0 && a.effect.target?.contains(C.el);
  for (let i = 0; i < 30 && C.root().getAnimations().some(busy); i++) await C.frame();
};
C.both = () => {
  const a = C.el.getBoundingClientRect(), z = C.z.getBoundingClientRect(), h = innerHeight, m = Math.min(60, h / 6);
  const t = a.y + a.height / 2, u = z.y + z.height / 2, out = y => y < m || y > h - m;
  if (!out(t) && !out(u)) return;
  if (Math.abs(t - u) < h - 2 * m) scrollBy({top: (t + u) / 2 - h / 2, behavior: 'instant'});
  else C.el.scrollIntoView({block: 'center', behavior: 'instant'});
};
// Where the other tiles are. They must not move when one of them is picked up.
C.others = async calm => {
  const list = [...C.root().querySelectorAll('[data-drag],[data-tile]')].filter(e => e !== C.el);
  const slides = a => a.playState == 'running' && list.includes(a.effect?.target);
  for (let i = 0; calm && i < 60 && C.root().getAnimations().some(slides); i++) await C.frame();
  return list.map(e => e.getBoundingClientRect()).map(r => [Math.round(r.x), Math.round(r.y)]);
};
// The places of the other tiles in a bank, without their animation. They must not change when one tile is pressed:
// a quick second press would meet another tile.
C.mates = () => {
  const bank = C.el.dataset.drag != null && !C.el.closest('[data-ordered]') ? C.el.parentElement : null;
  const at = e => { const r = bank.getBoundingClientRect(), own = e.offsetParent === bank; return own ? [r.x + scrollX + e.offsetLeft, r.y + scrollY + e.offsetTop] : [0, 0]; };
  const all = [...bank?.children || []].filter(e => e !== C.el && e.dataset.drag != null).map(e => [e, at(e)]);
  const [left, top] = [scrollX, scrollY];
  C.stayed = async () => {
    await C.frame();
    await C.frame();
    // The page may scroll to show the next gap. A bank then moves with the page, or sticks to the screen, or changes from one to the other: anything between is no jump.
    const [dx, dy] = [scrollX - left, scrollY - top], ok = (moved, by) => moved > Math.min(0, by) - 3 && moved < Math.max(0, by) + 3;
    return all.every(([e, [x, y]]) => { const [nx, ny] = e.parentElement === bank && bank.isConnected ? at(e) : [x, y]; return ok(nx - x, dx) && ok(ny - y, dy); });
  };
  return 1;
};
// A point of the zone C.z where the dragged tile gets the position i. The rule for positions
// is the one of index_at in ts-core/src/web/drag.rs.
C.spot = i => {
  const b = C.z.getBoundingClientRect(), all = [...C.z.querySelectorAll('[data-drag]')].filter(e => e.dataset.drag != C.load), n = Math.min(i, all.length);
  const hole = C.z.querySelector('.hole'), last = C.pen;
  if (last && hole && all.filter(e => e.compareDocumentPosition(hole) & 4).length == n) return last;
  const at = e => new DOMRect(b.x + C.z.clientLeft + e.offsetLeft, b.y + C.z.clientTop + e.offsetTop, e.offsetWidth, e.offsetHeight);
  const R = all.map(e => e.offsetParent === C.z ? at(e) : e.getBoundingClientRect()), column = R.length > 1 && R.slice(1).every((r, k) => r.top >= R[k].bottom - 2);
  const before = (x, y) => R.filter(r => column ? y > r.top + r.height / 2 : y > r.bottom || y >= r.top - 4 && x > r.left + r.width / 2).length;
  const good = ([x, y]) => x >= 0 && y >= 0 && x < innerWidth && y < innerHeight && before(x, y) == n && C.root().elementFromPoint(x, y)?.closest('[data-zone]') === C.z;
  if (last && !hole && good(last)) return last;
  const l = [], r = R.at(-1);
  if (!r) l.push([b.x + b.width / 2, b.y + b.height / 2]);
  else if (n < R.length) l.push([R[n].x + R[n].width / 4, R[n].y + R[n].height / 4]);
  else l.push([(r.right + b.right) / 2, r.y + r.height / 2], [r.x + r.width * .8, r.y + r.height * .8]);
  for (let y = 1; y < 16; y++) for (let x = 1; x < 16; x++) l.push([b.x + b.width * x / 16, b.y + b.height * y / 16]);
  return C.pen = l.find(p => good(p) && !(last && Math.hypot(p[0] - last[0], p[1] - last[1]) < 3)) || null;
};
C.side = () => { const b = C.z.getBoundingClientRect(); return b.y + b.height / 2 < innerHeight / 2 ? -1 : 1; };
C.sheet = () => {
  const e = C.el, c = e.localName == 'canvas' ? e : e.querySelector('canvas') || e;
  c.scrollIntoView({block: 'center', inline: 'nearest', behavior: 'instant'});
  const r = c.getBoundingClientRect();
  return [r.x, r.y, r.width, r.height];
};

// The focus and the way the Tab key takes.
C.where = p => {
  const a = C.root().activeElement, t = p && C.at(p);
  const none = t?.nodeType != 1 || t.id == 'ts-stage' || t.tabIndex < 0 && !t.closest('[data-roving]');
  const field = !!a && (a.localName == 'textarea' || a.localName == 'input' && !/checkbox|radio|range|button|file/.test(a.type));
  return {stage: none, same: !!a && a === t, field};
};
C.tabs = () => [...C.root().querySelectorAll('button,input,select,textarea,a[href],summary,[tabindex]')].filter(e => e.tabIndex >= 0 && !e.disabled && C.shown(e));
C.way = () => {
  const l = C.tabs(), g = C.el.closest('[data-roving]'), a = C.root().activeElement;
  const j = l.findIndex(e => e === C.el || g?.contains(e)), i = l.indexOf(a);
  const step = () => {
    if (j < 0) return null;
    if (a === C.el || g?.contains(a)) return 0;
    if (!a) return j + 1;
    if (i >= 0) return j - i;
    const k = l.filter(e => a.compareDocumentPosition(e) & 2).length;
    return j >= k ? j - k + 1 : j - k;
  };
  return [step(), l.length];
};
C.reached = () => {
  const a = C.root().activeElement;
  return a === C.el ? 1 : a && C.el.closest('[data-roving]')?.contains(a) ? 2 : 0;
};
C.hop = () => {
  const l = [...C.el.closest('[data-roving]').querySelectorAll('button,[tabindex]')].filter(C.shown);
  return [l.indexOf(C.el) - l.indexOf(C.root().activeElement), l.length];
};

// What would make a run depend on this computer, speak aloud, or send sound to a server.
delete window.SpeechRecognition;
delete window.webkitSpeechRecognition;
window.print = () => { C.prints++; window.dispatchEvent(new Event('beforeprint')); };
})()"#;

const CLOCK: &str = r#"(() => {
const C = window.__c, now0 = performance.now.bind(performance), set = setTimeout.bind(window), clear = clearTimeout.bind(window);
const timers = new Map, day = START - now0();
let speed = 1, page = now0(), real = page, n = 1e6, last = page;
const now = (r = now0()) => page + (r - real) * speed;
const arm = t => {
  clear(t.real);
  if (speed) t.real = set(() => { timers.delete(t.n); t.f(...t.x); }, Math.max(0, (t.at - now()) / speed));
};
C.rate = r => { page = now(); real = now0(); speed = r; timers.forEach(arm); };
window.setTimeout = (f, ms, ...x) => {
  const t = {n: ++n, f, x, at: now() + (+ms || 0)};
  timers.set(n, t);
  arm(t);
  return n;
};
window.clearTimeout = i => {
  const t = timers.get(i);
  clear(t ? t.real : i);
  timers.delete(i);
};
performance.now = () => now();
Date.now = () => day + now();
const stamp = Object.getOwnPropertyDescriptor(Event.prototype, 'timeStamp').get;
Object.defineProperty(Event.prototype, 'timeStamp', {configurable: true, get() { return now(stamp.call(this)); }});
// A wait counts from the last thing the learner did, as in the native tests.
C.did = () => { last = now(); };
C.sleep = async (ms, r) => {
  C.rate(r);
  // Not longer than ten real seconds at once, so that the checker hears from the page.
  const left = last + ms - now(), part = Math.min(left, 1e4 * r);
  await new Promise(ok => window.setTimeout(ok, part));
  if (part < left) return false;
  C.rate(1);
  return true;
};
})()"#;

pub struct Page<'a> {
    pub b: &'a mut Browser,
    pub helper: &'static str,
    pub clock: bool,
    pub strokes: usize,
}

#[derive(Clone, Copy)]
pub struct View {
    pub w: u32,
    pub h: u32,
    pub scale: f64,
    pub mobile: bool,
    pub dark: bool,
    pub still: bool,
    pub clock: bool,
}

impl View {
    pub const fn new(w: u32, h: u32) -> View {
        View { w, h, scale: 1.0, mobile: false, dark: false, still: false, clock: true }
    }
}

impl<'a> Page<'a> {
    pub fn new(b: &'a mut Browser, slug: &str, v: View) -> Result<Page<'a>, String> {
        b.page()?;
        b.size(v.w, v.h, v.scale, v.mobile)?;
        b.media(v.dark, v.still)?;
        b.call("Emulation.setTimezoneOverride", json!({ "timezoneId": "Asia/Taipei" }))?;
        b.before(&HELP.replace("TAG", &format!("tsumugu-applet-{slug}")))?;
        if v.clock {
            b.before(&CLOCK.replace("START", &START.to_string()))?;
        }
        Ok(Page { b, helper: "window.__c", clock: v.clock, strokes: 0 })
    }

    pub fn ask(&mut self, js: &str) -> Result<Value, String> {
        self.b.eval(&format!("(C=>({js}))({})", self.helper))
    }
    pub fn text(&mut self, js: &str) -> Result<String, String> {
        Ok(self.ask(js)?.as_str().unwrap_or_default().to_string())
    }

    pub fn open(&mut self, url: &str) -> Result<(), String> {
        self.b.open(url)?;
        self.ready()
    }
    pub fn reload(&mut self) -> Result<(), String> {
        let before = self.ask("performance.timeOrigin")?;
        self.b.call("Page.reload", json!({}))?;
        self.b.until(&format!("performance.timeOrigin!={before}&&!!window.__c"), 8000)?;
        self.ready()
    }
    pub fn ready(&mut self) -> Result<(), String> {
        let js = format!(
            "(C=>!!C&&C.count('ready')+C.count('error')>0&&!['','loading'].includes(C.host()?.dataset.state??''))({})",
            self.helper
        );
        if self.b.until(&js, 8000).is_err() {
            let state = self.text("C.host()?.dataset.state??''")?;
            let up = self.ask("!!C.host()?.shadowRoot")? == true;
            return Err(if up {
                format!("the applet is not ready after 8 seconds: data-state is \"{state}\"")
            } else {
                "the element was not set up within 8 seconds: it has no shadow root".into()
            });
        }
        let bad = self.text("C.ev.filter(e=>e.type=='applet:error').map(e=>e.detail.code+': '+e.detail.message).join('; ')")?;
        if !bad.is_empty() {
            return Err(format!("the applet did not start: applet:error {bad}"));
        }
        self.settle()
    }
    pub fn settle(&mut self) -> Result<(), String> {
        self.ask("C.frame().then(()=>document.fonts.ready).then(C.frame).then(()=>1)").map(|_| ())
    }
    pub fn freeze(&mut self, yes: bool) -> Result<(), String> {
        if self.clock {
            self.ask(if yes { "C.halt(true)" } else { "C.halt(false)" })?;
        }
        Ok(())
    }
}

pub fn own_page(site: &Site, play: &Play, name: &str, extra: &[(&str, Value)]) -> Result<String, String> {
    let tag = format!("<tsumugu-applet-{} standalone>", play.applet);
    let (head, tail) = play.page.split_once(&tag).ok_or("index.html does not hold the applet's element")?;
    let path = format!("/{}/check-{}-{name}.html", play.applet, play.name);
    site.put(&path, format!("{head}{tag}{}{tail}", config_child(&play.config(extra))));
    Ok(site.url(&path))
}

pub fn config_child(config: &Value) -> String {
    format!("<script type=\"application/json\">{}</script>", config.to_string().replace("</", "<\\/"))
}
