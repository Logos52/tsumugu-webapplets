use super::page::Page;
use serde::Deserialize;
use serde_json::{Value, json};
use std::cmp::Reverse;
use std::fs;
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Debug, Deserialize)]
pub struct Play {
    pub applet: String,
    config: Value,
    pub steps: Vec<Step>,
    #[serde(skip)]
    pub name: String,
    #[serde(skip)]
    pub page: String,
    #[serde(skip)]
    pub wordy: Arc<Value>,
}

const NOTE: &str =
    "with a long note, as a teacher may write it for a class that needs to know when the word is used and when another one is better";

fn wordy(dist: &Path) -> Result<Value, String> {
    let file = dist.join("packs/vocab.json");
    let bad = |e: String| format!("{}: {e}", file.display());
    let mut list: Value =
        serde_json::from_str(&fs::read_to_string(&file).map_err(|e| bad(e.to_string()))?).map_err(|e| bad(e.to_string()))?;
    let words = list["items"].as_array_mut().ok_or_else(|| bad("it has no items".into()))?;
    words.sort_by_key(|w| Reverse(w["hanzi"].as_str().map_or(0, |s| s.chars().count())));
    words.truncate(16);
    for w in words {
        w["gloss"] = json!(format!("{} ({NOTE})", w["gloss"].as_str().unwrap_or_default()));
    }
    Ok(list)
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Step {
    pub act: String,
    pub path: Option<Vec<usize>>,
    pub name: String,
    pub text: Option<String>,
    pub key: String,
    pub code: String,
    pub to: Option<Vec<usize>>,
    pub index: Option<usize>,
    pub points: Vec<[f64; 2]>,
    pub size: Option<[f64; 2]>,
    pub result: Value,
    pub ms: Option<f64>,
    pub state: String,
    pub results: usize,
    pub completes: usize,
}

impl Play {
    pub fn all(dir: &Path, dist: &Path) -> Result<Vec<Play>, String> {
        let files = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let mut names: Vec<String> = files
            .filter_map(|f| f.ok()?.file_name().to_str()?.strip_suffix(".json").map(String::from))
            .filter(|n| n.starts_with("play-"))
            .collect();
        names.push("play".into());
        names.sort();
        names.iter().map(|n| Play::read(dir, n, dist)).collect()
    }
    pub fn read(dir: &Path, name: &str, dist: &Path) -> Result<Play, String> {
        let file = dir.join(format!("{name}.json"));
        let text = fs::read_to_string(&file)
            .map_err(|e| format!("{}: {e}. The applet's tests write it: run cargo test for the applet first", file.display()))?;
        let mut p: Play = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?;
        if p.steps.is_empty() {
            return Err(format!("{}: there are no steps in it", file.display()));
        }
        p.name = name.into();
        let page = dist.join(&p.applet).join("index.html");
        p.page = fs::read_to_string(&page).map_err(|e| format!("{}: {e}. Build the applet first", page.display()))?;
        p.wordy = Arc::new(wordy(dist)?);
        Ok(p)
    }
    pub fn config(&self, extra: &[(&str, Value)]) -> Value {
        let mut c = self.config.clone();
        c["learnerId"] = "check".into();
        for (k, v) in extra {
            c[*k] = v.clone();
        }
        c
    }
    pub fn with_fault(&self, name: &str, at_the_start: bool) -> Play {
        let mut p = self.clone();
        p.config["options"] = json!({ "fault": name });
        if at_the_start {
            p.steps.clear();
        }
        p
    }
    pub fn first_result(&self) -> usize {
        self.steps.iter().position(|s| s.results > 0).map_or(self.steps.len(), |i| i + 1)
    }
}

impl Step {
    fn after(&self) -> String {
        format!("{},{},{}", self.state, self.results, self.completes)
    }
    fn say(&self) -> String {
        let name = |s: &str| if s.chars().count() > 40 { format!("{}…", s.chars().take(40).collect::<String>()) } else { s.to_string() };
        let text = self.text.as_deref().unwrap_or_default();
        match self.act.as_str() {
            "click" => format!("click \"{}\"", name(&self.name)),
            "type" => format!("type \"{}\" into \"{}\"", name(text), name(&self.name)),
            "set" => format!("set \"{}\" to \"{}\"", name(&self.name), name(text)),
            "key" => format!("press the key {}", if self.key == " " { "Space" } else { &self.key }),
            "drag" => format!("drag \"{}\" to position {}", name(&self.name), self.index.unwrap_or(0) + 1),
            "draw" => format!("draw a stroke on \"{}\"", self.name),
            "wait" => format!("wait {:.0} ms", self.ms.unwrap_or(0.0)),
            "device" => format!("the device answers: {text}"),
            "other" => format!("a result of {}", self.name),
            other => other.to_string(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hand {
    Mouse,
    Touch,
    Keys,
}

#[derive(Debug)]
pub enum End {
    Done,
    Fail(String),
    Stop(String),
}

#[derive(Clone, Copy, Debug)]
pub struct Way {
    pub hand: Hand,
    pub longest: f64,
    pub human: bool,
}

impl Way {
    pub fn new(hand: Hand) -> Way {
        Way { hand, longest: 4000.0, human: false }
    }
}

const PATIENCE: f64 = 6000.0;
const PAD: f64 = 1024.0;
const PEN: (f64, f64) = (32.0, 8.0);

struct Wrong(String);

impl From<String> for Wrong {
    fn from(e: String) -> Wrong {
        Wrong(e)
    }
}

fn wrong<T>(s: impl Into<String>) -> Result<T, Wrong> {
    Err(Wrong(s.into()))
}

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.0)
}

impl Page<'_> {
    pub fn play(
        &mut self,
        play: &Play,
        way: Way,
        range: Range<usize>,
        seen: &mut dyn FnMut(&mut Page, usize) -> Result<(), String>,
    ) -> End {
        let mut idle: Vec<usize> = vec![];
        for i in range {
            let s = &play.steps[i];
            let r = self.mark(way).and_then(|(from, sig)| {
                self.act(s, way)?;
                let stop = self.compare(play, i, from)?;
                if stop.is_none() && !matches!(s.act.as_str(), "wait" | "device" | "other") && !sig.is_null() && self.mark(way)?.1 == sig {
                    idle.push(i);
                }
                Ok(stop)
            });
            let place = format!("step {} of {}, {}", i + 1, play.steps.len(), s.say());
            match r {
                Ok(None) => {}
                Ok(Some(why)) => return End::Stop(format!("from {place}: {why}")),
                Err(Wrong(e)) => {
                    let hint = idle.last().map(|k| format!(". Step {}, {}, changed nothing on the screen", k + 1, play.steps[*k].say()));
                    return End::Fail(format!("{place}: {e}{}", hint.unwrap_or_default()));
                }
            }
            if let Err(e) = seen(self, i) {
                return End::Fail(format!("after {place}: {e}"));
            }
        }
        End::Done
    }

    fn mark(&mut self, way: Way) -> Result<(u64, Value), Wrong> {
        let v = self.ask(&format!("C.mark({})", !way.human))?;
        Ok((v[0].as_u64().unwrap_or(0), v[1].clone()))
    }

    fn compare(&mut self, play: &Play, i: usize, from: u64) -> Result<Option<String>, Wrong> {
        let s = &play.steps[i];
        let mut fits = vec![s.after()];
        for n in &play.steps[i + 1..] {
            if n.act != "device" && !(n.act == "wait" && n.ms.unwrap_or(0.0) <= 100.0) {
                break;
            }
            fits.push(n.after());
        }
        let device = s.act == "device";
        let ms = if device { 20_000.0 } else { PATIENCE };
        let got = self.ask(&format!("C.want({},{from},{ms})", json!(fits)))?;
        if got.is_null() {
            return Ok(None);
        }
        let now = format!("data-state is \"{}\", with {} results and {} completions", got[0].as_str().unwrap_or_default(), got[1], got[2]);
        let then = format!("the recording has \"{}\", {} and {}", s.state, s.results, s.completes);
        if device && s.text.as_deref() != Some("recorded") {
            let what = match s.text.as_deref() {
                Some("heard") => "this browser has no speech recognition",
                Some("photo") => "the camera of this browser shows a test picture",
                _ => "the test microphone of this browser answers differently",
            };
            return Ok(Some(format!("not checkable here, because {what}. Now {now}; {then}")));
        }
        if device && self.ask("C.mark()[0]")? != from {
            return Ok(Some(format!(
                "not checkable here, because the test microphone of this browser plays a tone and the applet judged it differently. Now {now}; {then}"
            )));
        }
        wrong(format!("after {:.0} seconds {now}; {then}", ms / 1000.0))
    }

    fn act(&mut self, s: &Step, way: Way) -> Result<(), Wrong> {
        if way.human && s.act != "wait" {
            self.ask("C.pause(350)")?;
        }
        match s.act.as_str() {
            "click" => {
                self.get(s, "full")?;
                self.ask("C.mates()")?;
                self.press(way)?;
                if self.ask("C.stayed()")? != true {
                    return wrong("the other tiles move when this one is pressed");
                }
            }
            "type" => {
                self.get(s, "part")?;
                match way.hand {
                    Hand::Keys => self.tab_to()?,
                    _ => self.tap(way)?,
                }
                if self.ask("C.reached()")? != 1 {
                    let on = self.text("C.desc(C.root().activeElement)")?;
                    return wrong(format!("the field does not take the focus, which is on {on}"));
                }
                self.b.type_over(s.text.as_deref().unwrap_or_default())?;
            }
            "set" => self.set(s, way)?,
            "key" => self.key(s, way)?,
            "drag" => self.drag(s, way)?,
            "draw" => self.draw(s, way)?,
            "wait" => {
                let ms = s.ms.unwrap_or(0.0);
                if self.clock {
                    while self.ask(&format!("C.sleep({ms},{})", (ms / way.longest).max(1.0)))? != true {}
                } else {
                    let mut left = ms;
                    while left > 0.0 {
                        self.ask(&format!("C.pause({})", left.min(10_000.0)))?;
                        left -= 10_000.0;
                    }
                }
                return Ok(());
            }
            "device" => return Ok(()),
            "other" => {
                self.ask(&format!("(C.other({{...{},learnerId:\"check\"}}),1)", s.result))?;
            }
            other => return wrong(format!("this checker does not know the step \"{other}\"")),
        }
        if self.clock {
            self.ask("C.did()")?;
        }
        Ok(())
    }

    fn get(&mut self, s: &Step, how: &str) -> Result<(), Wrong> {
        let bad = self.ask(&format!("C.get({},{},\"{how}\",{PATIENCE})", json!(s.path), json!(s.name)))?;
        bad.as_str().map_or(Ok(()), wrong)
    }

    fn aim(&mut self) -> Result<(f64, f64), Wrong> {
        let at = self.ask("C.still().then(()=>C.aim(C.el))")?;
        if let Some(by) = at.as_str() {
            let me = self.text("C.desc(C.el)")?;
            return wrong(format!("{me} is covered by {by}"));
        }
        Ok((num(&at[0]), num(&at[1])))
    }

    fn press(&mut self, way: Way) -> Result<(), Wrong> {
        if way.hand != Hand::Keys {
            return self.tap(way);
        }
        self.tab_to()?;
        let space = self.ask("C.el.localName=='input'&&/checkbox|radio/.test(C.el.type)")? == true;
        Ok(self.b.key(if space { " " } else { "Enter" }, "", false)?)
    }

    fn tap(&mut self, way: Way) -> Result<(), Wrong> {
        let at = self.aim()?;
        let before = self.ask("C.clicks")?;
        self.point(way.hand, way.human, &[at])?;
        if way.hand == Hand::Touch {
            self.ask(&format!("(async()=>{{for(let i=0;i<60&&C.clicks=={before};i++)await C.frame()}})()"))?;
        }
        Ok(())
    }

    pub fn click(&mut self) -> Result<(), String> {
        self.tap(Way::new(Hand::Mouse)).map_err(|Wrong(e)| e)
    }

    fn point(&mut self, hand: Hand, human: bool, at: &[(f64, f64)]) -> Result<(), Wrong> {
        let (Some(a), Some(z)) = (at.first(), at.last()) else { return Ok(()) };
        self.down(hand, *a)?;
        if human && at.len() == 1 {
            std::thread::sleep(Duration::from_millis(70));
        }
        self.along(hand, human, &at[1..])?;
        self.up(hand, *z)
    }
    fn down(&mut self, hand: Hand, at: (f64, f64)) -> Result<(), Wrong> {
        let ids = if hand == Hand::Touch {
            vec![self.b.send_touch("touchStart", Some(at))?]
        } else {
            vec![self.b.send_mouse("mouseMoved", at.0, at.1, false)?, self.b.send_mouse("mousePressed", at.0, at.1, true)?]
        };
        Ok(self.b.all(ids)?)
    }
    fn along(&mut self, hand: Hand, human: bool, at: &[(f64, f64)]) -> Result<(), Wrong> {
        let mut ids = vec![];
        for p in at {
            ids.push(if hand == Hand::Touch {
                self.b.send_touch("touchMove", Some(*p))?
            } else {
                self.b.send_mouse("mouseMoved", p.0, p.1, true)?
            });
            if human {
                std::thread::sleep(Duration::from_millis(16));
            }
        }
        Ok(self.b.all(ids)?)
    }
    fn up(&mut self, hand: Hand, at: (f64, f64)) -> Result<(), Wrong> {
        let id = if hand == Hand::Touch {
            self.b.send_touch("touchEnd", None)?
        } else {
            self.b.send_mouse("mouseReleased", at.0, at.1, false)?
        };
        self.b.all(vec![id])?;
        Ok(())
    }

    pub fn tab_to(&mut self) -> Result<(), String> {
        let me = self.text("C.desc(C.el)")?;
        let way = self.ask("C.way()")?;
        let all = way[1].as_i64().unwrap_or(0);
        let Some(n) = way[0].as_i64() else {
            return Err(format!("the keyboard cannot reach {me}: it is not a stop of the Tab key"));
        };
        let mut ids = vec![];
        for _ in 0..n.unsigned_abs() {
            ids.extend(self.b.send_key("Tab", "", n < 0)?);
        }
        self.b.all(ids)?;
        let mut left = all + 3;
        while self.ask("C.reached()")? == 0 {
            if left == 0 {
                return Err(format!("the keyboard cannot reach {me}: the Tab key was pressed {} times", n.abs() + all + 3));
            }
            left -= 1;
            self.b.key("Tab", "", false)?;
        }
        if self.ask("C.reached()")? == 1 {
            return Ok(());
        }
        let hop = self.ask("C.hop()")?;
        let (n, all) = (hop[0].as_i64().unwrap_or(0), hop[1].as_i64().unwrap_or(0));
        for (key, times) in [
            (if n < 0 { "ArrowLeft" } else { "ArrowRight" }, n.abs()),
            ("ArrowRight", all),
            ("ArrowLeft", all),
            ("ArrowDown", all),
            ("ArrowUp", all),
        ] {
            for _ in 0..times {
                self.b.key(key, "", false)?;
                if self.ask("C.reached()")? == 1 {
                    return Ok(());
                }
            }
        }
        Err(format!("the keyboard cannot reach {me}: the arrow keys do not lead to it inside its group"))
    }

    fn key(&mut self, s: &Step, way: Way) -> Result<(), Wrong> {
        let on = self.ask(&format!("C.where({})", json!(s.path)))?;
        let field = on["field"] == true;
        if way.hand == Hand::Touch && !field && self.ask(&format!("C.hot({})", json!(s.key)))? == true {
            return self.tap(way);
        }
        if on["stage"] != true && on["same"] != true {
            self.ask(&format!("C.el=C.at({}),1", json!(s.path)))?;
            self.tab_to()?;
        }
        self.b.key(&s.key, &s.code, false)?;
        Ok(())
    }

    fn set(&mut self, s: &Step, way: Way) -> Result<(), Wrong> {
        self.get(s, "part")?;
        let want = s.text.as_deref().unwrap_or_default();
        let kind = self.text("C.el.localName=='select'?'select':C.el.type||C.el.localName")?;
        match kind.as_str() {
            "checkbox" | "radio" => {
                if self.ask("C.el.checked")? != (want == "true") || kind == "radio" {
                    self.press(way)?;
                }
            }
            "select" => {
                let label = self.text(&format!("[...C.el.options].find(o=>o.value=={})?.text??''", json!(want)))?;
                self.reach(way)?;
                for c in label.chars() {
                    self.b.key(c.encode_utf8(&mut [0; 4]), "", false)?;
                }
            }
            "range" => {
                if way.hand != Hand::Keys {
                    let at = self.ask(&format!(
                        "C.still().then(()=>{{C.aim(C.el);const e=C.el,r=e.getBoundingClientRect(),a=+e.min||0,b=e.max===''?100:+e.max;return[r.x+8+(r.width-16)*({}-a)/(b-a),r.y+r.height/2]}})",
                        want.parse::<f64>().unwrap_or(0.0)
                    ))?;
                    self.point(way.hand, way.human, &[(num(&at[0]), num(&at[1]))])?;
                }
                self.reach(way)?;
                let n = num(&self.ask(&format!("Math.round(({}-C.el.value)/(+C.el.step||1))", want.parse::<f64>().unwrap_or(0.0)))?);
                for _ in 0..n.abs() as usize {
                    self.b.key(if n < 0.0 { "ArrowLeft" } else { "ArrowRight" }, "", false)?;
                }
            }
            other => return wrong(format!("this checker cannot set a control of the type {other}")),
        }
        let now = self.text(if want == "true" || want == "false" { "''+C.el.checked" } else { "''+C.el.value" })?;
        if now != want && kind != "radio" {
            return wrong(format!(
                "its value is \"{now}\" after the {} was used",
                if way.hand == Hand::Keys { "keyboard" } else { "pointer" }
            ));
        }
        Ok(())
    }
    fn reach(&mut self, way: Way) -> Result<(), Wrong> {
        if way.hand == Hand::Keys {
            self.tab_to()?;
        } else {
            self.ask("(C.el.focus(),1)")?;
        }
        Ok(())
    }

    fn drag(&mut self, s: &Step, way: Way) -> Result<(), Wrong> {
        self.get(s, "full")?;
        let index = s.index.unwrap_or(0);
        let ok = self.ask(&format!("(C.z=C.at({}),C.load=C.el.dataset.drag,C.pen=null,!!C.z?.dataset&&C.load!=null)", json!(s.to)))?;
        if ok != true {
            return wrong("the tile or the place for it is not on the screen");
        }
        if way.hand == Hand::Keys {
            if self.ask("C.el.tabIndex<0&&C.z.matches('button')?(C.el=C.z,true):false")? == true {
                self.tab_to()?;
                self.b.key("Enter", "", false)?;
                return Ok(());
            }
            self.tab_to()?;
            self.b.key(" ", "", false)?;
            if self.ask("C.frame().then(()=>C.root().querySelector('[data-drag][aria-pressed=true]')?.dataset.drag===C.load)")? != true {
                return wrong("the Space key did not pick the tile up");
            }
            self.ask(&format!("(C.all=[...C.z.querySelectorAll('[data-drag]')],C.el=C.all[{index}]&&!(C.all[{index}]===C.el&&!C.all[{index}+1])?C.all[{index}]:C.z,1)"))?;
            self.tab_to()?;
            self.b.key("Enter", "", false)?;
            return Ok(());
        }
        self.ask("C.still().then(()=>C.both()).then(C.frame)")?;
        let from = self.aim()?;
        self.down(way.hand, from)?;
        let dir = num(&self.ask("C.side()")?);
        let lift: Vec<_> = (1..=4).map(|k| (from.0 + f64::from(k), from.1 + f64::from(k) * 3.0 * dir)).collect();
        let before = self.ask("C.others(true)")?;
        self.along(way.hand, way.human, &lift)?;
        if self.ask("C.frame().then(()=>C.others(false))")? != before {
            return wrong("the other tiles jump when this one is picked up");
        }
        let mut at = lift[3];
        let h = num(&self.ask("innerHeight")?);
        for turn in 0..400 {
            let spot = self.ask(&format!("C.frame().then(()=>C.spot({index}))"))?;
            if let (Some(x), Some(y)) = (spot[0].as_f64(), spot[1].as_f64()) {
                if (x, y) == at {
                    return self.up(way.hand, at);
                }
                let n = if way.human { 24 } else { 6 };
                let path: Vec<_> =
                    (1..=n).map(|k| f64::from(k) / f64::from(n)).map(|k| (at.0 + (x - at.0) * k, at.1 + (y - at.1) * k)).collect();
                self.along(way.hand, way.human, &path)?;
                at = (x, y);
                continue;
            }
            let side = num(&self.ask("C.side()")?);
            at = (at.0, if side < 0.0 { 12.0 } else { h - 12.0 } + f64::from(turn % 2));
            self.along(way.hand, way.human, &[at])?;
        }
        self.up(way.hand, at)?;
        wrong(format!("no point of {} gives position {}", self.text("C.desc(C.z)")?, index + 1))
    }

    pub fn onward(&mut self, n: usize) -> Result<bool, String> {
        let did = self.ask(&format!("C.onward({n})"))?;
        if did == 2 {
            let r = self.ask("C.still().then(()=>C.sheet())")?;
            let at = |k: f64, m: f64| (num(&r[0]) + num(&r[2]) * k, num(&r[1]) + num(&r[3]) * m);
            let shift = n as f64 % 5.0 * 0.12;
            let _ = self.point(Hand::Mouse, false, &[at(0.2 + shift, 0.2), at(0.3 + shift, 0.5), at(0.35 + shift, 0.75)]);
        }
        if did == 3 {
            self.click()?;
        }
        if did != 0 {
            self.ask("C.quietly(C.host())")?;
        }
        Ok(did != 0)
    }

    fn draw(&mut self, s: &Step, way: Way) -> Result<(), Wrong> {
        self.get(s, "id")?;
        if way.hand == Hand::Keys {
            return self.draw_with_keys(s);
        }
        let r = self.ask("C.still().then(()=>C.sheet())")?;
        let (x, y, w, h) = (num(&r[0]), num(&r[1]), num(&r[2]), num(&r[3]));
        let [sw, sh] = s.size.unwrap_or([w, h]);
        let at: Vec<_> = s.points.iter().map(|p| (x + p[0] / sw * w, y + p[1] / sh * h)).collect();
        self.strokes += 1;
        self.b.pen = self.strokes.is_multiple_of(2);
        let drawn = self.point(way.hand, way.human, &at);
        self.b.pen = false;
        drawn
    }

    fn draw_with_keys(&mut self, s: &Step) -> Result<(), Wrong> {
        let [sw, sh] = s.size.unwrap_or([PAD, PAD]);
        let grid = |v: f64| ((v / PEN.1).round() * PEN.1).clamp(0.0, PAD);
        let mut corners: Vec<[f64; 2]> = simple(&s.points.iter().map(|p| [p[0] / sw * PAD, p[1] / sh * PAD]).collect::<Vec<_>>(), 10.0)
            .iter()
            .map(|p| [grid(p[0]), grid(p[1])])
            .collect();
        corners.dedup();
        self.ask("(C.el=C.el.tabIndex>=0?C.el:C.el.querySelector('[tabindex=\"0\"]')||C.el,1)")?;
        self.tab_to()?;
        if let [p] = s.points[..]
            && self.ask("C.el.dataset.pen==null")? == true
        {
            return self.choose_with_keys(p);
        }
        if let Ok(cell) = self.text("C.frame().then(()=>C.el.dataset.cell||'')")?.parse::<f64>() {
            return self.slide_with_keys(s, cell);
        }
        let pen = |me: &mut Self| -> Result<[f64; 2], Wrong> {
            let t = me.text("C.frame().then(()=>C.el.dataset.pen)")?;
            let mut n = t.split(',').map(|v| v.trim().parse::<f64>());
            match (n.next(), n.next()) {
                (Some(Ok(x)), Some(Ok(y))) => Ok([x, y]),
                _ => wrong(format!(
                    "{} has the focus and no data-pen=\"x,y\", so a stroke cannot be drawn with the keys",
                    me.text("C.desc(C.el)")?
                )),
            }
        };
        let mut at = pen(self)?;
        let last = corners.len().saturating_sub(1);
        for (i, to) in corners.iter().enumerate() {
            let there = |at: [f64; 2]| (at[0] - to[0]).abs() <= PEN.1 && (at[1] - to[1]).abs() <= PEN.1;
            for one_by_one in [false, true] {
                let mut ids = vec![];
                for (d, keys) in [(to[0] - at[0], ["ArrowLeft", "ArrowRight"]), (to[1] - at[1], ["ArrowUp", "ArrowDown"])] {
                    let (far, near) = ((d.abs() / PEN.0).floor() as usize, (d.abs() % PEN.0 / PEN.1).round() as usize);
                    for n in 0..far + near {
                        ids.extend(self.b.send_key(keys[usize::from(d > 0.0)], "", n >= far)?);
                        if one_by_one {
                            self.ask("C.frame().then(()=>1)")?;
                        }
                    }
                }
                self.b.all(ids)?;
                at = pen(self)?;
                if there(at) {
                    break;
                }
            }
            if !there(at) {
                return wrong(format!("the arrow keys moved the pen to {},{} instead of {},{}", at[0], at[1], to[0], to[1]));
            }
            self.b.key(if i == last { "Enter" } else { " " }, "", false)?;
        }
        Ok(())
    }

    fn slide_with_keys(&mut self, s: &Step, cell: f64) -> Result<(), Wrong> {
        let ends = if s.points.len() > 1 { [s.points.first(), s.points.last()] } else { [s.points.first(), None] };
        for p in ends.into_iter().flatten() {
            let mut left = 40;
            loop {
                let t = self.text("C.frame().then(()=>C.el.dataset.pen||'')")?;
                let at: Vec<f64> = t.split(',').filter_map(|v| v.parse().ok()).collect();
                let [x, y] = at[..] else { return wrong("a grid with data-cell has no data-pen=\"x,y\" while it has the focus") };
                let key = match (p[0] - x, p[1] - y) {
                    (d, _) if d.abs() > cell / 2.0 => ["ArrowLeft", "ArrowRight"][usize::from(d > 0.0)],
                    (_, d) if d.abs() > cell / 2.0 => ["ArrowUp", "ArrowDown"][usize::from(d > 0.0)],
                    _ => break,
                };
                if left == 0 {
                    return wrong(format!("the arrow keys never came to {},{}", p[0], p[1]));
                }
                left -= 1;
                self.b.key(key, "", false)?;
            }
            self.b.key("Enter", "", false)?;
        }
        Ok(())
    }

    fn choose_with_keys(&mut self, p: [f64; 2]) -> Result<(), Wrong> {
        for _ in 0..40 {
            self.b.key("ArrowRight", "", false)?;
            let t = self.text("C.frame().then(()=>C.el.dataset.spot||'')")?;
            let at: Vec<f64> = t.split(',').filter_map(|v| v.parse().ok()).collect();
            if matches!(at[..], [x, y] if (x - p[0]).abs() < 1.0 && (y - p[1]).abs() < 1.0) {
                self.b.key("Enter", "", false)?;
                return Ok(());
            }
        }
        wrong(format!("the arrow keys never came to the choice at {},{} (data-spot)", p[0], p[1]))
    }
}

fn simple(p: &[[f64; 2]], by: f64) -> Vec<[f64; 2]> {
    let (Some(a), Some(z)) = (p.first(), p.last()) else { return vec![] };
    let (dx, dy) = (z[0] - a[0], z[1] - a[1]);
    let off = |q: &[f64; 2]| {
        let (px, py) = (q[0] - a[0], q[1] - a[1]);
        let t = ((px * dx + py * dy) / (dx * dx + dy * dy).max(1e-9)).clamp(0.0, 1.0);
        (px - t * dx).hypot(py - t * dy)
    };
    match p.iter().map(off).enumerate().max_by(|a, b| a.1.total_cmp(&b.1)) {
        Some((i, d)) if d > by => {
            let mut left = simple(&p[..=i], by);
            left.pop();
            left.extend(simple(&p[i..], by));
            left
        }
        _ => vec![*a, *z],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_keeps_its_corners() {
        let p: Vec<[f64; 2]> = (0..=10).map(|i| [f64::from(i) * 10.0, 0.0]).chain((1..=10).map(|i| [100.0, f64::from(i) * 10.0])).collect();
        assert_eq!(simple(&p, 5.0), vec![[0.0, 0.0], [100.0, 0.0], [100.0, 100.0]]);
        assert_eq!(simple(&[[1.0, 1.0]], 5.0), vec![[1.0, 1.0], [1.0, 1.0]]);
    }

    #[test]
    fn a_recording_is_read() {
        let text = r#"{"applet":"x","config":{"seed":7},"steps":[
            {"act":"click","path":[1,0],"name":"Go","state":"ask","results":0,"completes":0},
            {"act":"drag","path":[1,2],"name":"我","to":[1,3],"index":2,"state":"done","results":1,"completes":1}]}"#;
        let p: Play = serde_json::from_str(text).expect("the format of the native tests");
        assert_eq!(p.config(&[("theme", "dark".into())]), json!({"seed": 7, "learnerId": "check", "theme": "dark"}));
        assert_eq!(p.first_result(), 2);
        assert_eq!(p.steps[1].after(), "done,1,1");
        assert_eq!(p.steps[1].say(), "drag \"我\" to position 3");
    }
}
