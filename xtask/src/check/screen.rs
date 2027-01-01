use super::Report;
use super::page::{Page, View, config_child, own_page};
use super::pixels::{Area, Colour, Picture};
use super::play::{End, Hand, Play, Way};
use crate::browser::{Browser, Site};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::time::Duration;

const LOOK: &str = r#"(() => {
const C = window.__c, ink = document.createElement('canvas').getContext('2d');
for (const k of ['focus', 'blur', 'focusin', 'focusout', 'input', 'change', 'keydown', 'keyup']) addEventListener(k, e => { if (C.quiet) e.stopImmediatePropagation(); }, true);

C.look = () => {
  const root = C.root(), page = document.scrollingElement, host = C.host().getBoundingClientRect(), x0 = scrollX, y0 = scrollY;
  const top = root.querySelector('[data-layer]');
  const out = {w: innerWidth, h: innerHeight, x: x0, y: y0, wide: page.scrollWidth, tall: page.scrollHeight, texts: [], controls: [], icons: [], shapes: [], outside: [], cut: [], lang: [], words: [], bar: 0};
  const layers = new Map, box = r => [r.left + x0, r.top + y0, r.right + x0, r.bottom + y0];
  for (const e of root.querySelectorAll('*')) {
    if (!/sticky|fixed/.test(getComputedStyle(e).position)) continue;
    layers.set(e, layers.size + 1);
    const r = e.getBoundingClientRect();
    if (r.height > 0 && r.bottom >= innerHeight - 1) out.bar = Math.max(out.bar, innerHeight - r.top);
  }
  const layer = e => { for (; e; e = e.parentElement) if (layers.has(e)) return layers.get(e); return 0; };
  C.list = [];
  // Only something that is drawn covers a text. The empty part of a neighbour's box does not.
  const drawn = (h, e) => {
    for (; h && !h.contains(e); h = h.parentElement) {
      const s = getComputedStyle(h);
      if (h.matches('canvas,img,svg,video,input,select,textarea') || s.backgroundImage != 'none' || !/^transparent$|[,/] *0\)$/.test(s.backgroundColor)) return true;
    }
    return false;
  };
  const text = (t, boxes, e, c, colour, size, bold) => {
    const open = boxes.map(b => {
      const x = (b[0] + b[2]) / 2 - x0, y = (b[1] + b[3]) / 2 - y0;
      if (b[1] < y0 || b[3] > y0 + innerHeight || x < 0 || x > innerWidth || c.clips.some(q => x + x0 < q.box[0] || x + x0 > q.box[2] || y + y0 < q.box[1] || y + y0 > q.box[3])) return false;
      const over = y => { const h = root.elementFromPoint(x, y); return h && !e.contains(h) && drawn(h, e) ? h : null; };
      const hit = over(y);
      if (hit) return [C.desc(hit), layer(hit)];
      // A bar can stand over a part of the text. A later step of the scrolling shows all of it.
      return ![b[1] - y0 + 1, b[3] - y0 - 1].map(over).some(h => h && layer(h) != c.layer);
    });
    out.texts.push({text: t.slice(0, 60), at: C.desc(e), boxes, open, colour, size, bold, fade: c.fade, group: c.group, off: c.off, layer: c.layer, control: c.control});
  };
  const write = (n, c) => {
    const t = n.data, a = t.search(/\S/), z = t.trimEnd().length, e = n.parentElement, s = getComputedStyle(e);
    if (a < 0 || c.away || s.visibility != 'visible') return;
    const g = document.createRange();
    g.setStart(n, a);
    g.setEnd(n, z);
    const lines = [...g.getClientRects()].filter(r => r.width > 0 && r.height > 0);
    if (!lines.length) return;
    ink.font = `${s.fontStyle} ${s.fontWeight} ${s.fontSize} ${s.fontFamily}`;
    const m = ink.measureText(t.slice(a, z)), up = m.fontBoundingBoxAscent, full = up + m.fontBoundingBoxDescent;
    // The drawn part of the letters. The box of a line is higher than that.
    const boxes = lines.map(r => {
      const b = box(r), k = r.height / full, base = b[1] + up * k, one = lines.length == 1 && Math.abs(m.width * k - r.width) < 2;
      if (c.turn || s.writingMode != 'horizontal-tb') {
        // The box of a turned text goes around its corners. The letters are inside.
        const lean = Math.abs(Math.sin(c.turn)), x = (b[3] - b[1]) * lean, y = (b[2] - b[0]) * lean;
        return [b[0] + x, b[1] + y, b[2] - x, b[3] - y];
      }
      return [one ? b[0] - m.actualBoundingBoxLeft * k : b[0], base - m.actualBoundingBoxAscent * k, one ? b[0] + m.actualBoundingBoxRight * k : b[2], base + m.actualBoundingBoxDescent * k];
    });
    let worst = 1;
    for (const q of c.clips) for (const b of boxes) {
      const over = Math.max(q.x ? Math.max(q.box[0] - b[0], b[2] - q.box[2]) : 0, q.y ? Math.max(q.box[1] - b[1], b[3] - q.box[3]) : 0);
      if (over > worst) { worst = over; out.cut.push([t.trim().slice(0, 60), C.desc(q.by), over]); }
    }
    if (/\p{Script=Han}/u.test(t) && c.lang != 'zh-Hant-TW') out.lang.push([t.trim().slice(0, 40), C.desc(e), c.lang]);
    const svg = e.ownerSVGElement;
    // What a printed sheet shows in gray is there to be written over.
    if (e.matches('text.trace')) return;
    text(t.trim(), boxes, e, c, svg ? s.fill : s.webkitTextFillColor, parseFloat(s.fontSize) * (svg ? lines[0].height / full : 1), +s.fontWeight >= 700);
  };
  const walk = (n, c) => {
    if (n.nodeType == 3) return write(n, c);
    if (n.nodeType != 1) return;
    const s = getComputedStyle(n), r = n.getBoundingClientRect(), seen = s.visibility == 'visible' && r.width > 0 && r.height > 0;
    if (s.display == 'none') return;
    c = {...c};
    if (layers.has(n)) c.layer = layers.get(n);
    if (s.clipPath != 'none' && r.width <= 1) c.away = true;
    if (s.transform != 'none') { const m = new DOMMatrix(s.transform); c.turn += Math.atan2(m.b, m.a); }
    if (+s.opacity < 1) { c.fade *= +s.opacity; c.group ??= box(r); }
    const said = n.lang || n.getAttribute('lang');
    if (said) c.lang = said;
    if (seen && !c.away && !c.clips.length && (r.left < host.left - 1 || r.right > host.right + 1)) out.outside.push([C.desc(n), Math.max(host.left - r.left, r.right - host.right)]);
    if (s.overflowX != 'visible' && s.display != 'inline') {
      const hide = v => v == 'hidden' || v == 'clip', l = r.left + x0 + n.clientLeft, t = r.top + y0 + n.clientTop;
      c.clips = [...c.clips, {x: hide(s.overflowX), y: hide(s.overflowY), box: [l, t, l + n.clientWidth, t + n.clientHeight], by: n}];
    }
    const field = n.matches('textarea,select,input:not([type=checkbox],[type=radio],[type=range],[type=file],[type=button])');
    if (n.matches(C.CONTROLS) || n.hasAttribute('tabindex') && n.tabIndex >= 0) {
      c.off ||= C.off(n);
      const link = s.display == 'inline' && (n.localName == 'a' && [...n.parentNode.childNodes].some(k => k !== n && k.textContent.trim()) || n.matches('.sen .w.tap'));
      // A press on the label counts for a small box.
      const label = /checkbox|radio|file/.test(n.type) && n.closest('label'), own = link ? n.getClientRects()[0] ?? r : r, around = label ? label.getBoundingClientRect() : own;
      const here = c.control;
      c.control = C.list.push(n) - 1;
      // A word inside a sentence is as wide as it is written, and at least 24 px (WCAG 2.5.8 frees targets in running text).
      // A key of a drawn keyboard is as wide as its row allows, as on every phone.
      const word = n.matches('.keys-zy > div > .key') || n.matches('.w.tap, .w.word') && n.closest('.line')?.querySelectorAll('.w').length > 1;
      out.controls.push({word, name: C.name(n), at: C.desc(n), kind: n.localName + '.' + (n.getAttribute('class') || n.type || ''), box: box(around), own: box(own), layer: c.layer, off: c.off, stop: n.tabIndex >= 0, seen: seen && !c.away, clear: c.fade < .1, link, hidden: !!n.closest('[aria-hidden=true]'), inside: here});
      if (n.dataset.word && !c.off && seen) out.words.push(c.control);
    }
    if (field && seen) {
      const t = n.localName == 'select' ? n.selectedOptions[0]?.text ?? '' : n.value || n.placeholder, hint = !n.value, l = parseFloat(s.paddingLeft), room = n.clientWidth - l - parseFloat(s.paddingRight);
      ink.font = `${s.fontStyle} ${s.fontWeight} ${s.fontSize} ${s.fontFamily}`;
      const w = ink.measureText(t).width, x = r.left + x0 + n.clientLeft + l, y = r.top + y0 + n.clientTop + parseFloat(s.paddingTop), h = Math.min(parseFloat(s.lineHeight) || r.height / 2, r.height);
      if (hint && w > room + 1 && n.localName == 'input') out.cut.push([t, C.desc(n), w - room]);
      if (/\p{Script=Han}/u.test(t) && c.lang != 'zh-Hant-TW') out.lang.push([t.slice(0, 40), C.desc(n), c.lang]);
      if (t) text(t, [[x, y, x + Math.min(w, room), y + h]], n, c, hint ? getComputedStyle(n, '::placeholder').color : s.color, parseFloat(s.fontSize), +s.fontWeight >= 700);
    }
    // Nothing but its edge or its fill shows where such a thing is. A zone without an edge
    // is a place to take tiles from, such as a bank of words.
    const bare = n.matches('button,[data-zone]') && (n.localName == 'button' || parseFloat(s.borderBottomWidth) > 0) && !n.textContent.trim() && !n.querySelector('svg,canvas,img') && getComputedStyle(n, '::after').content == 'none';
    if (seen && (field || bare) && !c.off) {
      const frame = n.closest('.write') || n, f = getComputedStyle(frame), side = ['Left', 'Bottom'].find(k => parseFloat(f[`border${k}Width`]) > 0);
      out.shapes.push({at: C.desc(n), box: box(frame.getBoundingClientRect()), edge: side ? f[`border${side}Color`] : null, fill: f.backgroundColor});
    }
    if (n.localName == 'svg' && c.control >= 0 && seen) {
      const all = new Set;
      for (const k of n.querySelectorAll('path,circle,rect,line,polyline,polygon,ellipse')) {
        const t = getComputedStyle(k);
        for (const v of [t.fill, t.stroke]) if (v != 'none' && !v.startsWith('url')) all.add(v);
      }
      // As with a text, a bar can stand over it, and a later step of the scrolling shows it.
      const under = [r.top + 1, (r.top + r.bottom) / 2, r.bottom - 1].map(y => root.elementFromPoint((r.left + r.right) / 2, y)).some(h => h && layer(h) != c.layer);
      if (!under) out.icons.push({at: C.desc(C.list[c.control]), box: box(r), colours: [...all], fade: c.fade, off: c.off});
    }
    for (const k of n.childNodes) walk(k, c);
  };
  walk(top || C.top(), {layer: 0, clips: [], turn: 0, fade: 1, group: null, off: false, control: -1, lang: '', away: false});
  return out;
};
// What lies over the middle of each control, wherever the page is scrolled to.
C.cover = () => {
  const x = scrollX, y = scrollY, out = C.list.map(e => C.off(e) || !C.shown(e) ? null : C.aim(e));
  scrollTo({left: x, top: y, behavior: 'instant'});
  return out.map(v => typeof v == 'string' ? v : null);
};
C.hide = yes => {
  const l = C.root().adoptedStyleSheets.filter(s => s !== C.sheet0);
  if (!C.sheet0) (C.sheet0 = new CSSStyleSheet).replaceSync(`*, ::before, ::after, ::placeholder { -webkit-text-fill-color: transparent !important; text-shadow: none !important; text-decoration-color: transparent !important; caret-color: transparent !important }
    :is(button, a, summary, [role=button], [data-drag]) svg, .fx { visibility: hidden !important } svg text { fill: transparent !important }`);
  C.root().adoptedStyleSheets = yes ? [...l, C.sheet0] : l;
};
C.finish = () => { for (const a of C.root().getAnimations()) try { a.finish(); } catch {} };
C.moving = () => C.root().getAnimations().filter(a => a.playState == 'running' && a.effect?.target && !a.effect.target.closest('[data-playback],.watch')).map(a => C.desc(a.effect.target));
C.keep = () => { C.old = C.root().activeElement; C.spotY = scrollY; };
C.back = () => {
  C.quiet = true;
  C.old?.isConnected ? C.old.focus({preventScroll: true}) : C.root().activeElement?.blur();
  C.quiet = false;
  scrollTo({top: C.spotY, behavior: 'instant'});
};
// How the style of each control changes when it gets the focus.
C.rings = () => {
  const names = ['outlineStyle', 'outlineWidth', 'outlineColor', 'boxShadow', 'borderTopColor', 'borderTopWidth', 'backgroundColor', 'color', 'textDecorationLine'];
  return C.list.map(e => {
    if (C.off(e) || !C.shown(e) || e.tabIndex < 0 && !e.dataset.word) return null;
    const on = e.type == 'file' && e.closest('label') || e.localName == 'canvas' && e.closest('.pad') || e.localName == 'textarea' && e.closest('.write') || e, read = () => { const s = getComputedStyle(on); return names.map(k => s[k]); };
    C.root().activeElement?.blur();
    const before = read();
    e.focus({preventScroll: true, focusVisible: true});
    return [C.root().activeElement === e, before, read()];
  });
};
})()"#;

#[derive(Debug, Deserialize)]
struct Look {
    w: f64,
    h: f64,
    x: f64,
    y: f64,
    wide: f64,
    tall: f64,
    texts: Vec<Text>,
    controls: Vec<Control>,
    icons: Vec<Icon>,
    shapes: Vec<Shape>,
    outside: Vec<(String, f64)>,
    cut: Vec<(String, String, f64)>,
    lang: Vec<(String, String, String)>,
    words: Vec<usize>,
    bar: f64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Text {
    text: String,
    at: String,
    boxes: Vec<Area>,
    open: Vec<Value>,
    colour: String,
    size: f64,
    bold: bool,
    fade: f64,
    group: Option<Area>,
    off: bool,
    layer: i64,
    control: i64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Control {
    name: String,
    at: String,
    kind: String,
    #[serde(rename = "box")]
    area: Area,
    own: Area,
    layer: i64,
    off: bool,
    stop: bool,
    seen: bool,
    clear: bool,
    link: bool,
    word: bool,
    hidden: bool,
    inside: i64,
}

#[derive(Debug, Deserialize)]
struct Icon {
    at: String,
    #[serde(rename = "box")]
    area: Area,
    colours: Vec<String>,
    fade: f64,
    off: bool,
}

#[derive(Debug, Deserialize)]
struct Shape {
    at: String,
    #[serde(rename = "box")]
    area: Area,
    edge: Option<String>,
    fill: String,
}

fn wide(a: &Area) -> f64 {
    a[2] - a[0]
}
fn high(a: &Area) -> f64 {
    a[3] - a[1]
}
fn shared(a: &Area, b: &Area, min: f64) -> Option<(f64, f64)> {
    let (w, h) = (a[2].min(b[2]) - a[0].max(b[0]), a[3].min(b[3]) - a[1].max(b[1]));
    (w > min && h > min).then_some((w, h))
}

fn overlaps(l: &Look) -> Vec<String> {
    let mut bad = vec![];
    for (i, a) in l.texts.iter().enumerate() {
        for b in &l.texts[i + 1..] {
            if a.layer != b.layer || a.fade < 0.1 || b.fade < 0.1 {
                continue;
            }
            if let Some((w, h)) = a.boxes.iter().flat_map(|p| b.boxes.iter().filter_map(|q| shared(p, q, 2.0))).next() {
                bad.push(format!(
                    "the texts \"{}\" ({}) and \"{}\" ({}) lie over each other by {w:.0} x {h:.0} px",
                    a.text, a.at, b.text, b.at
                ));
            }
        }
        for (k, c) in l.controls.iter().enumerate() {
            let around = |mut i: i64| {
                while i >= 0 && i != k as i64 {
                    i = l.controls.get(i as usize).map_or(-1, |c| c.inside);
                }
                i >= 0
            };
            if a.layer != c.layer || c.clear || !c.seen || around(a.control) {
                continue;
            }
            if let Some((w, h)) = a.boxes.iter().find_map(|p| shared(p, &c.own, 2.0)) {
                bad.push(format!("the text \"{}\" ({}) and the control {} lie over each other by {w:.0} x {h:.0} px", a.text, a.at, c.at));
            }
        }
        for o in &a.open {
            if let Some(by) = o[0].as_str().filter(|_| o[1] == a.layer) {
                bad.push(format!("the text \"{}\" ({}) is covered by {by}", a.text, a.at));
            }
        }
    }
    let all: Vec<_> = l.controls.iter().enumerate().filter(|(_, c)| c.seen && !c.clear).collect();
    for (n, (i, a)) in all.iter().enumerate() {
        for (j, b) in &all[n + 1..] {
            if a.layer == b.layer
                && b.inside != *i as i64
                && a.inside != *j as i64
                && let Some((w, h)) = shared(&a.own, &b.own, 2.0)
            {
                bad.push(format!("the controls {} and {} lie over each other by {w:.0} x {h:.0} px", a.at, b.at));
            }
        }
    }
    bad
}

fn disorder(l: &Look) -> Vec<String> {
    let all: Vec<_> = l.controls.iter().filter(|c| c.seen && !c.clear && c.inside < 0).collect();
    let mut bad = vec![];
    for w in all.windows(2) {
        let (a, b) = (w[0], w[1]);
        let (p, q) = (&a.own, &b.own);
        let row = p[3].min(q[3]) - p[1].max(q[1]) > 0.5 * high(p).min(high(q));
        let left = row && q[2] <= p[0] + 2.0;
        let above = q[3] <= p[1] + 2.0 && q[0] < p[2] && q[2] > p[0];
        if a.layer == b.layer && (left || above) {
            bad.push(format!(
                "{} comes after {} in the document but stands {} it on the screen",
                b.at,
                a.at,
                if left { "to the left of" } else { "above" }
            ));
        }
    }
    bad
}

fn small(l: &Look) -> Vec<String> {
    l.controls
        .iter()
        .filter(|c| c.seen && !c.link && (wide(&c.area) < if c.word { 23.5 } else { 43.5 } || high(&c.area) < 43.5))
        .map(|c| format!("{} is {:.0} x {:.0} px, and at least 44 x 44 is needed", c.at, wide(&c.area), high(&c.area)))
        .collect()
}

fn contrast(l: &Look, pic: &Picture) -> Vec<String> {
    let mut bad = vec![];
    let here = |a: &Area| [a[0] - l.x, a[1] - l.y, a[2] - l.x, a[3] - l.y];
    let read = |css: &str, bad: &mut Vec<String>| {
        let c = Colour::read(css);
        if c.is_none() {
            bad.push(format!("the colour {css} is in a form this checker does not read"));
        }
        c
    };
    for t in &l.texts {
        if t.fade < 0.1 || (t.off && t.fade < 1.0) {
            continue;
        }
        let Some(ink) = read(&t.colour, &mut bad) else { continue };
        let need = if t.size >= 24.0 || (t.bold && t.size >= 18.66) { 3.0 } else { 4.5 };
        let mut worst: Option<(f64, Colour, Colour)> = None;
        for (b, _) in t.boxes.iter().zip(&t.open).filter(|(_, o)| **o == true) {
            for under in pic.colours(here(b), 0.04) {
                let mut shown = ink.over(under, 1.0);
                if let Some(g) = t.group.as_ref().map(here) {
                    shown = shown.over(pic.at(g[0] - 3.0, g[1] - 3.0), t.fade);
                }
                let c = shown.contrast(under);
                if worst.is_none_or(|w| c < w.0) {
                    worst = Some((c, shown, under));
                }
            }
        }
        if let Some((c, a, b)) = worst.filter(|w| w.0 < need) {
            bad.push(format!(
                "the text \"{}\" ({}) has a contrast of {c:.2}:1 ({} on {}, {:.0} px{}), and {need}:1 is needed",
                t.text,
                t.at,
                a.hex(),
                b.hex(),
                t.size,
                if t.bold { " bold" } else { "" }
            ));
        }
    }
    let inside = |a: &Area| a[0] >= 0.0 && a[1] >= 0.0 && a[2] <= l.w && a[3] <= l.h;
    for i in l.icons.iter().filter(|i| !(i.off && i.fade < 1.0) && inside(&here(&i.area))) {
        let behind = pic.colours(here(&i.area), 0.1);
        let all: Vec<Colour> = i.colours.iter().filter_map(|c| read(c, &mut bad)).filter(|c| c.0[3] > 0.0).collect();
        let best = all.iter().map(|c| behind.iter().map(|b| c.over(*b, i.fade).contrast(*b)).fold(21.0, f64::min)).fold(0.0, f64::max);
        if !all.is_empty() && best < 3.0 {
            bad.push(format!("the icon of {} has a contrast of {best:.2}:1, and 3:1 is needed", i.at));
        }
    }
    for s in &l.shapes {
        let a = here(&s.area);
        if !inside(&a) {
            continue;
        }
        let y = (a[1] + a[3]) / 2.0;
        let (outside, within) = (pic.at(a[0] - 3.0, y), pic.at(a[0] + 5.0, y));
        let mut best = within.contrast(outside);
        if let Some(e) = s.edge.as_deref().and_then(|c| read(c, &mut bad)) {
            best = best.max(e.over(outside, 1.0).contrast(outside)).max(e.over(within, 1.0).contrast(within));
        }
        if best < 3.0 {
            bad.push(format!("the edge of {} has a contrast of {best:.2}:1 (fill {}), and 3:1 is needed", s.at, s.fill));
        }
    }
    bad
}

const CHECKS: [(&str, &str); 13] = [
    ("width", "nothing is wider than the applet"),
    ("cut", "no text is cut off"),
    ("overlap", "nothing lies over its neighbour"),
    ("size", "every control is at least 44 x 44 px"),
    ("covered", "every control can be pressed in its middle"),
    ("contrast", "text has a contrast of 4.5:1, large text, icons and edges 3:1"),
    ("focus", "every control shows when it has the focus"),
    ("names", "every control has a name for screen readers"),
    ("order", "controls come in the order of the document"),
    ("language", "Chinese text is marked as zh-Hant-TW"),
    ("motion", "nothing moves when less motion is asked for"),
    ("dictionary", "the card of a word opens, fits, closes, and gives the focus back"),
    ("panels", "How to play and Settings open and close"),
];

struct Finds {
    size: String,
    seen: BTreeSet<(usize, String)>,
    list: Vec<(usize, String)>,
    screens: usize,
    words: usize,
}

impl Finds {
    fn add(&mut self, check: &str, place: &str, what: impl IntoIterator<Item = String>) {
        let n = CHECKS.iter().position(|c| c.0 == check).expect("a check of the list");
        for w in what {
            if self.seen.insert((n, w.clone())) {
                self.list.push((n, format!("{w}. Screen: {place}, {}", self.size)));
            }
        }
    }
}

const PLAIN: [&str; 7] = ["width", "cut", "overlap", "size", "covered", "order", "language"];

struct Auditor {
    f: Finds,
    dark: bool,
    plain: bool,
    rings: BTreeSet<String>,
    cards: BTreeSet<String>,
    screens: BTreeSet<i64>,
}

impl Auditor {
    fn new(size: String, dark: bool, plain: bool) -> Auditor {
        Auditor {
            f: Finds { size, seen: BTreeSet::new(), list: vec![], screens: 0, words: 0 },
            dark,
            plain,
            rings: BTreeSet::new(),
            cards: BTreeSet::new(),
            screens: BTreeSet::new(),
        }
    }

    fn tell(&self, how: &str, out: &mut Report) {
        for (n, (name, what)) in CHECKS.iter().enumerate() {
            if *name == "motion" && !self.dark || self.plain && !PLAIN.contains(name) {
                continue;
            }
            let found: Vec<_> = self.f.list.iter().filter(|(k, _)| *k == n).collect();
            for (_, text) in found.iter().take(8) {
                out.fail("screen", name, text.clone());
            }
            if found.len() > 8 {
                out.fail("screen", name, format!("{} more of this kind", found.len() - 8));
            }
            if found.is_empty() {
                let of = match *name {
                    "dictionary" if self.f.words == 0 => "no screen has a word that opens it".to_string(),
                    "dictionary" => format!("{what}: {} words tried", self.f.words),
                    _ => format!("{what}: {} screens", self.f.screens),
                };
                out.pass("screen", name, format!("{how}: {of}"));
            }
        }
    }
}

pub const WIDTH: u32 = 320;
pub const HEIGHT: u32 = 640;
const DESKTOP: (u32, u32) = (1100, 800);
pub const PRESSES: usize = 16;

pub fn desktop(b: &mut Browser, site: &Site, play: &Play) -> Result<Report, String> {
    let (w, h) = DESKTOP;
    let mut p = Page::new(b, &play.applet, View::new(w, h))?;
    p.b.before(LOOK)?;
    p.open(&own_page(site, play, "desktop", &[])?)?;
    let mut a = Auditor::new(format!("{w} px wide"), false, true);
    a.screen(&mut p, "at the start")?;
    let end = p.play(play, Way::new(Hand::Mouse), 0..play.steps.len(), &mut |p, i| a.screen(p, &format!("after step {}", i + 1)));
    let mut out = Report { log: p.b.log(), ..Report::default() };
    if let End::Fail(why) = end {
        out.fail("screen", "steps", format!("{w} px wide: {why}"));
    }
    a.tell(&format!("{w} px wide"), &mut out);
    Ok(out)
}

pub fn roam(b: &mut Browser, site: &Site, play: &Play, seed: u64) -> Result<Report, String> {
    let long = seed == 0;
    let how = if long { "with long words and meanings".to_string() } else { format!("with other items, seed {seed}") };
    let mut p = Page::new(b, &play.applet, View::new(WIDTH, HEIGHT))?;
    p.b.before(LOOK)?;
    let extra = [("seed", json!(seed + 100)), ("vocab", (*play.wordy).clone())];
    p.open(&own_page(site, play, &format!("roam-{seed}"), &extra[..if long { 2 } else { 1 }])?)?;
    let mut a = Auditor::new(format!("{WIDTH} px wide, {how}"), false, true);
    a.screen(&mut p, "at the start")?;
    for n in 0..PRESSES {
        if !p.onward(n)? {
            break;
        }
        a.screen(&mut p, &format!("after {} presses", n + 1))?;
    }
    let errors = p.text("C.ev.filter(e=>e.type=='applet:error').map(e=>e.detail.code+': '+e.detail.message).join('; ')")?;
    let mut out = Report { log: p.b.log(), ..Report::default() };
    if !errors.is_empty() {
        out.fail("screen", "errors", format!("{how}: applet:error came: {errors}"));
    }
    a.tell(&how, &mut out);
    Ok(out)
}

pub fn screens(b: &mut Browser, site: &Site, play: &Play, dark: bool) -> Result<Report, String> {
    let theme = if dark { "dark" } else { "light" };
    let mut p = Page::new(b, &play.applet, View { dark, still: dark, ..View::new(WIDTH, HEIGHT) })?;
    p.b.before(LOOK)?;
    p.open(&own_page(site, play, theme, &[])?)?;
    let mut a = Auditor::new(format!("{WIDTH} px wide, {theme}"), dark, false);
    a.screen(&mut p, "at the start")?;
    a.panels(&mut p)?;
    let end = p.play(play, Way::new(Hand::Mouse), 0..play.steps.len(), &mut |p, i| a.screen(p, &format!("after step {}", i + 1)));
    let mut log = p.b.log();
    let mut out = Report::default();
    match end {
        End::Done => {}
        End::Stop(why) => out.skip("screen", "steps", format!("{theme}: {why}")),
        End::Fail(why) => out.fail("screen", "steps", format!("{theme}, {WIDTH} px wide: {why}")),
    }
    let path = format!("/{}/check-fault-{theme}.html", play.applet);
    let bad = config_child(&play.config(&[("locale", "xx".into())]));
    let tag = format!("<tsumugu-applet-{} standalone>", play.applet);
    site.put(&path, play.page.replace(&tag, &format!("{tag}{bad}")));
    p.b.open(&site.url(&path))?;
    p.b.until("!!window.__c&&__c.count('error')>0", 8000)?;
    p.settle()?;
    a.screen(&mut p, "for a wrong configuration")?;
    let late = p.b.log();
    log.requests.extend(late.requests);
    log.lines.extend(late.lines);
    out.log = log;
    a.tell(theme, &mut out);
    Ok(out)
}

impl Auditor {
    fn screen(&mut self, p: &mut Page, when: &str) -> Result<(), String> {
        let state = p.text("C.host().dataset.state")?;
        let place = format!("state \"{state}\", {when}");
        if self.dark {
            let moving = p.ask("C.moving()")?;
            let list = moving.as_array().into_iter().flatten().filter_map(Value::as_str);
            self.f.add("motion", &place, list.map(|e| format!("an animation runs on {e}")));
        }
        let sig = p.ask("C.sig()")?.as_i64().unwrap_or(0);
        if !self.screens.insert(sig) {
            return Ok(());
        }
        self.f.screens += 1;
        if self.dark {
            self.motion(p, &place)?;
        }
        p.freeze(true)?;
        p.ask("(C.finish(),C.keep(),1)")?;
        let words = self.look(p, &place)?;
        if !self.plain && !words.is_empty() && self.cards.insert(state) {
            self.dictionary(p, &place, words.len())?;
        }
        p.ask("(C.back(),1)")?;
        self.screens.insert(p.ask("C.frame().then(()=>C.sig())")?.as_i64().unwrap_or(0));
        p.freeze(false)
    }

    fn look(&mut self, p: &mut Page, place: &str) -> Result<Vec<usize>, String> {
        p.ask("(scrollTo({top:0,behavior:'instant'}),1)")?;
        let mut y = 0.0;
        loop {
            let look = |p: &mut Page| -> Result<Look, String> {
                serde_json::from_value(p.ask("C.look()")?).map_err(|e| format!("the page script and the checker do not fit: {e}"))
            };
            let l = look(p)?;
            if !self.plain {
                p.ask("(C.hide(true),1)")?;
                let pic = Picture::read(&p.b.picture(true)?)?;
                p.ask("(C.hide(false),1)")?;
                self.f.add("contrast", place, contrast(&l, &pic));
            }
            self.f.add("overlap", place, overlaps(&l));
            if y <= 0.0 {
                self.still_checks(&l, place);
            }
            let last = y + l.h >= l.tall - 1.0;
            if last {
                break;
            }
            y += (l.h - (l.bar + 40.0).max(100.0)).max(100.0);
            p.ask(&format!("(scrollTo({{top:{y},behavior:'instant'}}),1)"))?;
        }
        let l: Look = serde_json::from_value(p.ask("C.look()")?).map_err(|e| e.to_string())?;
        let cover = p.ask("C.cover()")?;
        let under = l.controls.iter().enumerate().filter_map(|(i, c)| cover[i].as_str().map(|by| format!("{} is covered by {by}", c.at)));
        self.f.add("covered", place, under.collect::<Vec<_>>());
        if !self.plain {
            self.names(p, &l, place)?;
            self.focus(p, &l, place)?;
        }
        Ok(l.words)
    }

    fn still_checks(&mut self, l: &Look, place: &str) {
        let first = l.outside.first().map(|o| format!(": {} reaches {:.0} px beyond its edge", o.0, o.1)).unwrap_or_default();
        if l.wide > l.w + 1.0 {
            self.f.add("width", place, [format!("the page is {:.0} px wide in a window of {:.0} px{first}", l.wide, l.w)]);
        } else if !first.is_empty() {
            self.f.add("width", place, [format!("something is wider than the applet{first}")]);
        }
        self.f.add("cut", place, l.cut.iter().map(|(t, by, n)| format!("the text \"{t}\" is cut off by {by}: {n:.0} px are missing")));
        self.f.add("size", place, small(l));
        self.f.add("order", place, disorder(l));
        self.f.add(
            "language",
            place,
            l.lang.iter().map(|(t, at, lang)| {
                format!(
                    "the Chinese text \"{t}\" in {at} has {}",
                    if lang.is_empty() { "no lang".to_string() } else { format!("lang=\"{lang}\"") }
                )
            }),
        );
    }

    fn names(&mut self, p: &mut Page, l: &Look, place: &str) -> Result<(), String> {
        let hidden = l.controls.iter().filter(|c| c.hidden && c.stop && c.seen);
        self.f.add("names", place, hidden.map(|c| format!("{} can have the focus but is hidden from screen readers", c.at)));
        let tree = p.b.call("Accessibility.getFullAXTree", json!({}))?;
        for n in tree["nodes"].as_array().into_iter().flatten() {
            let can = n["properties"].as_array().into_iter().flatten().any(|q| q["name"] == "focusable" && q["value"]["value"] == true);
            let named = n["name"]["value"].as_str().is_some_and(|s| !s.trim().is_empty());
            let Some(id) = n["backendDOMNodeId"].as_u64().filter(|_| can && !named && n["ignored"] != true) else { continue };
            let d = p.b.call("DOM.describeNode", json!({ "backendNodeId": id }))?;
            let list: Vec<&str> = d["node"]["attributes"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            let get = |k: &str| list.as_chunks::<2>().0.iter().find(|a| a[0] == k).map(|a| a[1]);
            let tag = d["node"]["localName"].as_str().unwrap_or_default();
            let control = matches!(tag, "button" | "input" | "select" | "textarea" | "a" | "summary") || get("role") == Some("button");
            if control || get("tabindex").is_some_and(|t| !t.starts_with('-')) {
                let role = n["role"]["value"].as_str().unwrap_or_default();
                let class = get("id").map(|i| format!("#{i}")).or(get("class").map(|c| format!(".{}", c.replace(' ', "."))));
                self.f.add("names", place, [format!("<{tag}{}> ({role}) has no name", class.unwrap_or_default())]);
            }
        }
        Ok(())
    }

    fn focus(&mut self, p: &mut Page, l: &Look, place: &str) -> Result<(), String> {
        p.ask("(C.quiet=true,1)")?;
        p.b.key("Shift", "ShiftLeft", false)?;
        let rings = p.ask("C.rings()")?;
        for (i, c) in l.controls.iter().enumerate() {
            let r = &rings[i];
            if r.is_null() {
                continue;
            }
            if r[0] != true {
                self.f.add("focus", place, [format!("{} does not take the focus", c.at)]);
            } else if r[1] == r[2] {
                self.f.add("focus", place, [format!("{} looks the same with and without the focus", c.at)]);
            } else if self.rings.insert(c.kind.clone()) {
                let js = |on: bool| {
                    format!(
                        "(C.root().activeElement?.blur(),C.list[{i}].scrollIntoView({{block:'center',behavior:'instant'}}),{on}&&C.list[{i}].focus({{preventScroll:true}}),C.hide(true),(r=>[r.left,r.top,r.right,r.bottom])(C.list[{i}].getBoundingClientRect()))"
                    )
                };
                let at = p.ask(&js(false))?;
                let before = Picture::read(&p.b.picture(true)?)?;
                p.ask(&js(true))?;
                let after = Picture::read(&p.b.picture(true)?)?;
                let side = |k: usize| at[k].as_f64().unwrap_or(0.0);
                let a = [side(0) - 8.0, side(1) - 8.0, side(2) + 8.0, side(3) + 8.0];
                let (n, need) = (ring(&before, &after, a), (wide(&a) + high(&a) - 32.0) * 0.8);
                if (n as f64) < need {
                    self.f.add(
                        "focus",
                        place,
                        [format!(
                            "the focus ring of {} hardly shows: {n} pixels change with a contrast of 3:1, and {need:.0} are needed",
                            c.at
                        )],
                    );
                }
            }
        }
        p.ask("(C.hide(false),C.root().activeElement?.blur(),C.quiet=false,1)").map(|_| ())
    }

    fn motion(&mut self, p: &mut Page, place: &str) -> Result<(), String> {
        let busy = p.ask("(async()=>{const n=C.loops;for(let i=0;i<4;i++)await C.frame();return C.loops-n>=3||!!C.root().querySelector('video,animate,animateTransform,animateMotion')})()")?;
        if busy != true {
            return Ok(());
        }
        p.ask("(C.keep(),C.quiet=true,C.root().activeElement?.blur(),C.quiet=false,1)")?;
        let skip: Vec<Area> = serde_json::from_value(
            p.ask("[...C.root().querySelectorAll('[data-playback]')].map(e=>{const r=e.getBoundingClientRect();return[r.left,r.top,r.right,r.bottom]})")?,
        )
        .map_err(|e| e.to_string())?;
        let mut pics = vec![];
        for _ in 0..3 {
            pics.push(Picture::read(&p.b.picture(true)?)?);
            std::thread::sleep(Duration::from_millis(120));
        }
        if let (Some(a), Some((b, n))) = (pics[0].differs(&pics[1], &skip), pics[1].differs(&pics[2], &skip))
            && a.1 + n > 12
        {
            let who = p.text(&format!("C.desc(C.root().elementFromPoint({},{}))", (b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0))?;
            self.f.add(
                "motion",
                place,
                [format!("{who} keeps moving in an area of {:.0} x {:.0} px, and it has no data-playback", wide(&b), high(&b))],
            );
        }
        p.ask("(C.back(),1)").map(|_| ())
    }

    fn dictionary(&mut self, p: &mut Page, place: &str, words: usize) -> Result<(), String> {
        let first = self.f.words == 0;
        for (keys, n) in [(false, words - 1), (true, 1.min(words - 1))] {
            self.f.words += 1;
            p.ask(&format!("(C.el=[...C.root().querySelectorAll('[data-word]')].filter(e=>C.shown(e)&&!C.off(e))[{n}],1)"))?;
            let word = p.text("C.desc(C.el)")?;
            let with = if keys { "the Enter key" } else { "a click" };
            if let Err(e) = if keys { p.tab_to() } else { p.click() } {
                self.f.add("dictionary", place, [e]);
                continue;
            }
            if keys {
                p.b.key("Enter", "", false)?;
            }
            let card = "C.root().querySelector('[role=dialog]')";
            if p.ask(&format!("C.until(()=>{card},1500)"))? != true {
                self.f.add("dictionary", place, [format!("{with} on {word} opens no card")]);
                continue;
            }
            p.ask("(C.finish(),C.frame().then(()=>1))")?;
            let tree = p.b.call("Accessibility.getFullAXTree", json!({}))?;
            let told = tree["nodes"].as_array().into_iter().flatten().any(|n| {
                n["ignored"] != true && n["role"]["value"] == "dialog" && n["name"]["value"].as_str().is_some_and(|s| !s.trim().is_empty())
            });
            if !told {
                self.f.add("dictionary", place, [format!("the card of {word} is not a named dialog in the accessibility tree")]);
            }
            let r = p.ask(&format!("(r=>[r.left,r.top,r.right,r.bottom,innerWidth,innerHeight])({card}.getBoundingClientRect())"))?;
            let v = |i: usize| r[i].as_f64().unwrap_or(0.0);
            if v(0) < -1.0 || v(1) < -1.0 || v(2) > v(4) + 1.0 || v(3) > v(5) + 1.0 {
                self.f.add(
                    "dictionary",
                    place,
                    [format!(
                        "the card of {word} is not inside the window: it goes from {:.0},{:.0} to {:.0},{:.0} in a window of {:.0} x {:.0} px",
                        v(0),
                        v(1),
                        v(2),
                        v(3),
                        v(4),
                        v(5)
                    )],
                );
            }
            if first && !keys {
                p.ask("(C.before=C.el,C.place=scrollY,1)")?;
                self.look(p, &format!("dictionary card, {place}"))?;
                p.ask(&format!("(C.el=C.before,scrollTo({{top:C.place,behavior:'instant'}}),{card}.focus(),1)"))?;
            }
            p.b.key("Escape", "", false)?;
            if p.ask(&format!("C.until(()=>!{card},1500)"))? != true {
                self.f.add("dictionary", place, [format!("the card of {word} stays open after the Escape key")]);
                p.ask("(C.root().querySelector('[role=dialog] button[aria-label=Close]')?.click(),C.frame().then(()=>1))")?;
                continue;
            }
            if p.ask("C.frame().then(()=>C.reached())")? != 1 {
                let on = p.text("C.desc(C.root().activeElement)")?;
                self.f.add("dictionary", place, [format!("after the card of {word} closes, the focus is on {on} and not on the word")]);
            }
        }
        Ok(())
    }

    fn panels(&mut self, p: &mut Page) -> Result<(), String> {
        p.freeze(true)?;
        for id in ["ts-help", "ts-settings"] {
            if p.ask(&format!("!!(C.el=C.root().getElementById('{id}'))"))? != true {
                self.f.add("panels", "at the start", [format!("there is no button #{id}")]);
                continue;
            }
            if let Err(e) = p.click() {
                self.f.add("panels", "at the start", [e]);
                continue;
            }
            let panel = "C.root().querySelector('[data-layer=panel]')";
            if p.ask(&format!("C.until(()=>{panel},1500)"))? != true {
                self.f.add("panels", "at the start", [format!("the button #{id} opens nothing")]);
                continue;
            }
            p.ask("(C.finish(),C.before=C.el,1)")?;
            self.look(p, &format!("the panel of #{id}"))?;
            p.ask(&format!("(C.el=C.before,{panel}.focus(),1)"))?;
            p.b.key("Escape", "", false)?;
            if p.ask(&format!("C.until(()=>!{panel},1500)"))? != true {
                self.f.add("panels", "at the start", [format!("the panel of #{id} stays open after the Escape key")]);
            } else if p.ask("C.frame().then(()=>C.reached())")? != 1 {
                self.f.add("panels", "at the start", [format!("the focus does not go back to #{id} when its panel closes")]);
            }
        }
        p.ask("(C.quiet=true,C.root().activeElement?.blur(),C.quiet=false,scrollTo({top:0,behavior:'instant'}),1)")?;
        p.freeze(false)
    }
}

fn ring(before: &Picture, after: &Picture, a: Area) -> usize {
    let mut n = 0;
    for y in a[1].max(0.0) as usize..(a[3].max(0.0) as usize).min(before.h) {
        for x in a[0].max(0.0) as usize..(a[2].max(0.0) as usize).min(before.w) {
            let (x, y) = (x as f64, y as f64);
            n += usize::from(before.at(x, y).contrast(after.at(x, y)) >= 3.0);
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(controls: Vec<Control>, texts: Vec<Text>) -> Look {
        Look {
            w: 320.0,
            h: 640.0,
            x: 0.0,
            y: 0.0,
            wide: 320.0,
            tall: 640.0,
            texts,
            controls,
            icons: vec![],
            shapes: vec![],
            outside: vec![],
            cut: vec![],
            lang: vec![],
            words: vec![],
            bar: 0.0,
        }
    }
    fn control(at: &str, area: Area) -> Control {
        Control { at: at.into(), area, own: area, seen: true, stop: true, inside: -1, ..Control::default() }
    }
    fn text(t: &str, b: Area) -> Text {
        Text { text: t.into(), boxes: vec![b], open: vec![true.into()], fade: 1.0, control: -1, ..Text::default() }
    }

    #[test]
    fn the_order_of_rows_and_columns_is_accepted() {
        let grid = vec![
            control("a", [0.0, 0.0, 50.0, 50.0]),
            control("b", [60.0, 0.0, 110.0, 50.0]),
            control("c", [0.0, 60.0, 50.0, 110.0]),
            control("d", [200.0, 0.0, 250.0, 50.0]),
        ];
        assert_eq!(disorder(&look(grid, vec![])), Vec::<String>::new());
        let turned = vec![control("a", [60.0, 0.0, 110.0, 50.0]), control("b", [0.0, 0.0, 50.0, 50.0])];
        assert_eq!(disorder(&look(turned, vec![])).len(), 1);
        let upside = vec![control("a", [0.0, 60.0, 50.0, 110.0]), control("b", [0.0, 0.0, 50.0, 50.0])];
        assert_eq!(disorder(&look(upside, vec![])).len(), 1);
    }

    #[test]
    fn overlaps_are_found_once_they_are_visible() {
        let near = look(vec![], vec![text("a", [0.0, 0.0, 50.0, 20.0]), text("b", [49.0, 0.0, 90.0, 20.0])]);
        assert!(overlaps(&near).is_empty());
        let over = look(vec![], vec![text("a", [0.0, 0.0, 50.0, 20.0]), text("b", [40.0, 0.0, 90.0, 20.0])]);
        assert_eq!(overlaps(&over), ["the texts \"a\" () and \"b\" () lie over each other by 10 x 20 px"]);
        let mut own = text("a", [10.0, 10.0, 40.0, 30.0]);
        own.control = 0;
        assert!(overlaps(&look(vec![control("k", [0.0, 0.0, 50.0, 50.0])], vec![own.clone()])).is_empty());
        own.control = -1;
        assert_eq!(overlaps(&look(vec![control("k", [0.0, 0.0, 50.0, 50.0])], vec![own])).len(), 1);
    }

    #[test]
    fn small_controls_are_named_with_their_size() {
        let l = look(vec![control("k", [0.0, 0.0, 30.0, 44.0])], vec![]);
        assert_eq!(small(&l), ["k is 30 x 44 px, and at least 44 x 44 is needed"]);
    }
}
