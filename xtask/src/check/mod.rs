mod embed;
mod faults;
mod page;
mod pixels;
mod play;
mod screen;
mod speed;

use crate::browser::{Browser, Log, Site};
use crate::build::{self, Crate};
use page::{Page, View, own_page};
use play::{End, Hand, Play, Way};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

const GROUPS: [&str; 10] = ["embed", "mouse", "touch", "keyboard", "screen", "offline", "reload", "network", "size", "speed"];

const USAGE: &str = "usage: cargo xtask check [applet ...] [options]

  applet         a number or a slug. Without one, every applet that has a play.json
  --only a,b     only these groups: embed, mouse, touch, keyboard, screen, offline, reload, network, size, speed
  --speed        also measure the speed. It takes about 40 seconds for each applet
  --shots        also write a picture of every screen to target/check/shots/{slug}/
  --play         build the fast way, for working on an applet. Leaves out size and speed
  --no-build     check what is in dist/ now
  --faults       prove the check itself: plant faults in the smoke applet and see that each one is reported
  --jobs N       how many browsers work at the same time (half the cores, at most 8)";

const MOST_BYTES: usize = 1_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Pass,
    Fail,
    #[serde(rename = "not checked")]
    Skip,
    Note,
}

#[derive(Clone, Debug, Serialize)]
pub struct Check {
    pub group: &'static str,
    pub check: String,
    pub verdict: Verdict,
    pub text: String,
}

#[derive(Debug, Default)]
pub struct Report {
    pub checks: Vec<Check>,
    pub log: Log,
}

impl Report {
    fn add(&mut self, group: &'static str, check: &str, verdict: Verdict, text: String) {
        self.checks.push(Check { group, check: check.into(), verdict, text });
    }
    pub fn pass(&mut self, group: &'static str, check: &str, text: impl Into<String>) {
        self.add(group, check, Verdict::Pass, text.into());
    }
    pub fn fail(&mut self, group: &'static str, check: &str, text: impl Into<String>) {
        self.add(group, check, Verdict::Fail, text.into());
    }
    pub fn skip(&mut self, group: &'static str, check: &str, text: impl Into<String>) {
        self.add(group, check, Verdict::Skip, text.into());
    }
    pub fn note(&mut self, group: &'static str, check: &str, text: impl Into<String>) {
        self.add(group, check, Verdict::Note, text.into());
    }
}

struct Options {
    names: Vec<String>,
    only: Vec<&'static str>,
    play: bool,
    shots: bool,
    build: bool,
    faults: bool,
    jobs: usize,
}

fn cores() -> usize {
    std::thread::available_parallelism().map_or(4, |n| (n.get() / 2).clamp(2, 8))
}

fn options(args: &[String]) -> Result<Options, String> {
    let mut o = Options { names: vec![], only: vec![], play: false, shots: false, build: true, faults: false, jobs: cores() };
    let (mut only, mut speed) = (None, false);
    let mut args = args.iter();
    while let Some(a) = args.next() {
        let (name, value) = a.split_once('=').map_or((a.as_str(), None), |(n, v)| (n, Some(v.to_string())));
        let mut value = || value.clone().or_else(|| args.next().cloned()).ok_or_else(|| format!("{name} needs a value\n\n{USAGE}"));
        match name {
            "--play" => o.play = true,
            "--shots" => o.shots = true,
            "--speed" => speed = true,
            "--no-build" => o.build = false,
            "--faults" => o.faults = true,
            "--jobs" => o.jobs = value()?.parse().ok().filter(|n| (1..=32).contains(n)).ok_or("--jobs needs a number from 1 to 32")?,
            "--only" => only = Some(value()?),
            _ if name.starts_with('-') => return Err(format!("the option {name} is not known\n\n{USAGE}")),
            _ => o.names.push(a.clone()),
        }
    }
    match only {
        Some(list) => {
            for g in list.split(',').map(str::trim).filter(|g| !g.is_empty()) {
                let g = GROUPS
                    .iter()
                    .find(|x| **x == g)
                    .ok_or_else(|| format!("there is no group {g}. The groups are {}", GROUPS.join(", ")))?;
                o.only.push(g);
            }
            if speed && !o.only.contains(&"speed") {
                o.only.push("speed");
            }
        }
        None => o.only.extend(GROUPS.iter().filter(|g| **g != "speed" || speed)),
    }
    if o.play && o.only.contains(&"speed") {
        return Err("the speed is measured on the release build: leave --play out".into());
    }
    Ok(o)
}

struct Subject {
    of: Crate,
    plays: Vec<Play>,
    left: usize,
    found: Vec<(Part, Report)>,
    seconds: BTreeMap<&'static str, f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Embed,
    Play(Hand),
    Screen { dark: bool },
    Desktop,
    Roam { seed: u64 },
    Offline,
    Reload,
    Shots { w: u32, dark: bool },
    ShotsLong,
    Speed,
}

impl Part {
    fn group(self) -> &'static str {
        match self {
            Part::Embed => "embed",
            Part::Play(Hand::Mouse) => "mouse",
            Part::Play(Hand::Touch) => "touch",
            Part::Play(Hand::Keys) => "keyboard",
            Part::Screen { .. } | Part::Desktop | Part::Roam { .. } | Part::Shots { .. } | Part::ShotsLong => "screen",
            Part::Offline => "offline",
            Part::Reload => "reload",
            Part::Speed => "speed",
        }
    }
}

pub fn check(root: &Path, args: &[String]) -> Result<(), String> {
    let o = options(args)?;
    if o.faults {
        return faults::faults(root, o.jobs);
    }
    let chosen = build::chosen(root, &o.names)?;
    let list: Vec<Crate> =
        if o.names.is_empty() { chosen.into_iter().filter(|c| c.dir.join("play.json").is_file()).collect() } else { chosen };
    if list.is_empty() {
        return Err("no applet has a play.json. The applets' tests write it: run cargo test first".into());
    }
    if o.build {
        let mut args: Vec<String> = list.iter().map(|c| c.name.clone()).collect();
        args.extend(o.play.then(|| "--play".to_string()));
        build::build(root, &args)?;
    }
    let dist = build::dist(root);
    let out = root.join("target/check");
    fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;

    let mut parts = vec![];
    let want = |g: &str| o.only.contains(&g);
    if want("embed") {
        parts.push(Part::Embed);
    }
    parts.extend([Hand::Mouse, Hand::Touch, Hand::Keys].map(Part::Play).into_iter().filter(|p| want(p.group())));
    if want("screen") {
        parts.extend([Part::Screen { dark: false }, Part::Screen { dark: true }, Part::Desktop]);
        parts.extend((0..3).map(|seed| Part::Roam { seed }));
    }
    parts.extend([Part::Offline, Part::Reload].into_iter().filter(|p| want(p.group())));
    if want("network") && parts.is_empty() {
        parts.push(Part::Play(Hand::Mouse));
    }
    if o.shots {
        parts.extend([(360, false), (1024, false), (360, true)].map(|(w, dark)| Part::Shots { w, dark }));
        parts.push(Part::ShotsLong);
    }

    let mut subjects = vec![];
    let mut queue: Vec<(usize, usize, Part)> = vec![];
    for (i, of) in list.into_iter().enumerate() {
        let plays = Play::all(&of.dir, &dist)?;
        if o.shots {
            let _ = fs::remove_dir_all(out.join("shots").join(&of.slug));
        }
        let before = queue.len();
        queue.extend(parts.iter().map(|p| (i, 0, *p)));
        let again = parts.iter().filter(|p| matches!(p, Part::Play(_) | Part::Screen { .. }));
        queue.extend((1..plays.len()).flat_map(|n| again.clone().map(move |p| (i, n, *p))));
        subjects.push(Mutex::new(Subject { of, plays, left: queue.len() - before, found: vec![], seconds: BTreeMap::new() }));
    }
    let site = Site::with_short_sounds(dist.clone())?;
    let next = AtomicUsize::new(0);
    let work = || {
        let mut browser = None;
        while let Some((i, n, part)) = queue.get(next.fetch_add(1, Ordering::Relaxed)) {
            run(&mut browser, &site, &subjects[*i], *n, *part, &out);
        }
    };
    std::thread::scope(|s| {
        for _ in 0..o.jobs.min(queue.len()) {
            s.spawn(work);
        }
    });
    if want("speed") {
        let mut browser = None;
        for s in &subjects {
            run(&mut browser, &site, s, 0, Part::Speed, &out);
        }
    }

    let mut rows = vec![];
    for s in subjects {
        let s = s.into_inner().unwrap_or_else(PoisonError::into_inner);
        let row = finish(s, &o, &site, &dist);
        let file = out.join(format!("{}.json", row.applet));
        let text = serde_json::to_string_pretty(&row).map_err(|e| e.to_string())?;
        fs::write(&file, text + "\n").map_err(|e| format!("{}: {e}", file.display()))?;
        rows.push(row);
    }
    print!("{}", table(&rows, &o.only));
    let bad = rows.iter().filter(|r| !r.pass).count();
    if bad == 0 { Ok(()) } else { Err(format!("{bad} of {} applets failed. The details are in {}", rows.len(), out.display())) }
}

fn run(browser: &mut Option<Browser>, site: &Site, subject: &Mutex<Subject>, n: usize, part: Part, out: &Path) {
    let begin = Instant::now();
    let play = subject.lock().unwrap_or_else(PoisonError::into_inner).plays[n].clone();
    let mut report = Err(String::new());
    for _ in 0..2 {
        report = match browser.take().map_or_else(Browser::launch, Ok) {
            Ok(mut b) => {
                let r = one(&mut b, site, &play, part, out);
                if b.alive() {
                    *browser = Some(b);
                }
                r
            }
            Err(e) => Err(e),
        };
        if browser.is_some() {
            break;
        }
    }
    let mut report = report.unwrap_or_else(|e| {
        let mut r = Report::default();
        r.fail(part.group(), "run", e);
        r
    });
    if n > 0 {
        report.checks.iter_mut().for_each(|c| c.text = format!("{}.json: {}", play.name, c.text));
    }
    let mut s = subject.lock().unwrap_or_else(PoisonError::into_inner);
    *s.seconds.entry(part.group()).or_default() += (begin.elapsed().as_secs_f64() * 100.0).round() / 100.0;
    s.found.push((part, report));
    s.left = s.left.saturating_sub(1);
    if s.left == 0 {
        let bad = s.found.iter().flat_map(|f| &f.1.checks).filter(|c| c.verdict == Verdict::Fail).count();
        let time: f64 = s.seconds.values().sum();
        eprintln!("{:>3} {:<36} {time:>5.1} s  {}", s.of.no, s.of.slug, if bad == 0 { "ok".into() } else { format!("{bad} problems") });
    }
}

fn one(b: &mut Browser, site: &Site, play: &Play, part: Part, out: &Path) -> Result<Report, String> {
    match part {
        Part::Embed => embed::embed(b, site, play),
        Part::Play(hand) => repeat(b, site, play, hand),
        Part::Screen { dark } => screen::screens(b, site, play, dark),
        Part::Desktop => screen::desktop(b, site, play),
        Part::Roam { seed } => screen::roam(b, site, play, seed),
        Part::Offline => offline(b, site, play),
        Part::Reload => reload(b, site, play),
        Part::Shots { w, dark } => shots(b, site, play, w, dark, &out.join("shots").join(&play.applet)),
        Part::ShotsLong => shots_long(b, site, play, &out.join("shots").join(&play.applet)),
        Part::Speed => speed::speed(b, site, play),
    }
}

const WINDOW: View = View::new(1024, 768);

fn note_end(p: &mut Page, play: &Play, end: End, group: &'static str, out: &mut Report) -> Result<bool, String> {
    let errors = p.text("C.ev.filter(e=>e.type=='applet:error').map(e=>e.detail.code+': '+e.detail.message).join('; ')")?;
    if !errors.is_empty() {
        out.fail(group, "errors", format!("applet:error came while the steps were repeated: {errors}"));
    }
    match end {
        End::Done => {
            let n = play.steps.len();
            out.pass(group, "steps", format!("all {n} steps give the recorded states, results and completions"));
            return Ok(true);
        }
        End::Fail(why) => out.fail(group, "steps", why),
        End::Stop(why) => out.skip(group, "steps", why),
    }
    Ok(false)
}

fn repeat(b: &mut Browser, site: &Site, play: &Play, hand: Hand) -> Result<Report, String> {
    let group = Part::Play(hand).group();
    let view = if hand == Hand::Touch { View { mobile: true, ..View::new(360, 740) } } else { WINDOW };
    let url = own_page(site, play, group, &[])?;
    let way = Way::new(hand);
    let mut out = Report::default();
    let mut p = Page::new(b, &play.applet, view)?;
    p.open(&url)?;
    let mut end = p.play(play, way, 0..play.steps.len(), &mut |_, _| Ok(()));
    if matches!(end, End::Fail(_)) && play.steps.iter().any(|s| s.ms.unwrap_or(0.0) > way.longest) {
        p = Page::new(p.b, &play.applet, view)?;
        p.open(&url)?;
        end = p.play(play, Way { longest: f64::INFINITY, ..way }, 0..play.steps.len(), &mut |_, _| Ok(()));
    }
    note_end(&mut p, play, end, group, &mut out)?;
    out.log = p.b.log();
    Ok(out)
}

fn offline(b: &mut Browser, site: &Site, play: &Play) -> Result<Report, String> {
    let mut out = Report::default();
    let mut p = Page::new(b, &play.applet, WINDOW)?;
    p.open(&own_page(site, play, "offline", &[])?)?;
    let mut quiet = 0;
    for _ in 0..100 {
        p.ask("C.pause(40)")?;
        quiet = if p.b.open_requests() == 0 { quiet + 1 } else { 0 };
        if quiet == 3 {
            break;
        }
    }
    out.log = p.b.log();
    p.b.offline(true)?;
    let end = p.play(play, Way::new(Hand::Mouse), 0..play.steps.len(), &mut |_, _| Ok(()));
    let mut log = p.b.log();
    let asked: BTreeSet<String> = log.requests.iter().filter(|r| site.has(&r.url) && !r.cached).map(|r| r.url.clone()).collect();
    let (sounds, asked): (Vec<String>, Vec<String>) = asked.into_iter().partition(|u| u.contains("/audio/"));
    if let Some(first) = sounds.first() {
        out.fail(
            "offline",
            "recordings",
            format!("{} recordings were not loaded before the network went away, such as {first}", sounds.len()),
        );
    }
    let more = asked.len().saturating_sub(3);
    let mut asked: Vec<String> = asked.into_iter().take(3).collect();
    if more > 0 {
        asked.push(format!("{more} more"));
    }
    let end = match end {
        End::Fail(why) if !asked.is_empty() => {
            End::Fail(format!("{why}. Without the network the applet asked for {}", asked.join(" and ")))
        }
        End::Done if !asked.is_empty() => {
            out.note(
                "offline",
                "requests",
                format!("without the network the applet asked for {} and went on without it", asked.join(" and ")),
            );
            End::Done
        }
        other => other,
    };
    note_end(&mut p, play, end, "offline", &mut out)?;
    log.lines.retain(|l| !l.contains("ERR_INTERNET_DISCONNECTED"));
    log.requests.retain(|r| !site.has(&r.url));
    out.log.lines.extend(log.lines);
    out.log.requests.extend(log.requests);
    Ok(out)
}

fn records(p: &mut Page) -> Result<Value, String> {
    let js = "Object.fromEntries(Object.keys(localStorage).filter(k=>k.startsWith('tsumugu:')).sort().map(k=>[k,localStorage[k]]))";
    let mut last = p.ask(js)?;
    for _ in 0..20 {
        p.ask("C.pause(350)")?;
        let now = p.ask(js)?;
        if now == last {
            break;
        }
        last = now;
    }
    Ok(last)
}

fn results_in(records: &Value) -> usize {
    let logs = records.as_object().into_iter().flatten().filter(|(k, _)| k.contains("log"));
    logs.filter_map(|(_, v)| v.as_str()).map(|t| t.lines().filter(|l| !l.trim().is_empty()).count()).sum()
}

fn changes(before: &Value, after: &Value) -> Vec<String> {
    let keys: BTreeSet<&String> = [before, after].into_iter().filter_map(Value::as_object).flat_map(|o| o.keys()).collect();
    let short = |v: &Value| v.as_str().map_or("nothing".to_string(), |t| t.chars().take(160).collect());
    keys.into_iter()
        .filter(|k| before[k.as_str()] != after[k.as_str()])
        .map(|k| format!("{k} was {} and is {}", short(&before[k.as_str()]), short(&after[k.as_str()])))
        .collect()
}

fn reload(b: &mut Browser, site: &Site, play: &Play) -> Result<Report, String> {
    let mut out = Report::default();
    let mut p = Page::new(b, &play.applet, WINDOW)?;
    let url = own_page(site, play, "reload", &[])?;
    p.open(&url)?;
    let n = play.steps.len();
    let stop = if play.first_result() < n { play.first_result() } else { (n / 2).max(1) };
    let end = p.play(play, Way::new(Hand::Mouse), 0..stop, &mut |_, _| Ok(()));
    if !matches!(end, End::Done) {
        note_end(&mut p, play, end, "reload", &mut out)?;
        out.log = p.b.log();
        return Ok(out);
    }
    let sent = play.steps[stop - 1].results;
    let before = records(&mut p)?;
    let (kept, place) = (results_in(&before), format!("after step {stop} of {n}"));
    if kept != sent {
        out.fail("reload", "results", format!("{place} there are {kept} results in the learner's records, and {sent} were sent"));
    }
    if let Err(e) = p.reload() {
        out.fail("reload", "start", format!("after a reload {place}: {e}"));
        out.log = p.b.log();
        return Ok(out);
    }
    out.pass("reload", "start", format!("the applet starts again without an error when the page is reloaded {place}"));
    let mut changed = changes(&before, &records(&mut p)?);
    if changed.is_empty() {
        p.reload()?;
        changed = changes(&before, &records(&mut p)?);
    }
    if changed.is_empty() {
        out.pass("reload", "records", format!("the learner's records are the same after a reload, with {kept} results"));
    } else {
        out.fail("reload", "records", format!("a reload {place} changed the learner's records: {}", changed.join("; ")));
    }
    p.b.call("Page.navigate", json!({ "url": "about:blank" }))?;
    p.b.call("Storage.clearDataForOrigin", json!({ "origin": site.url(""), "storageTypes": "local_storage" }))?;
    p.open(&url)?;
    let end = p.play(play, Way::new(Hand::Mouse), 0..n, &mut |_, _| Ok(()));
    note_end(&mut p, play, end, "reload", &mut out)?;
    out.log = p.b.log();
    Ok(out)
}

struct Shots<'a> {
    dir: &'a Path,
    view: View,
    name: String,
    seen: BTreeSet<(String, usize)>,
}

impl Shots<'_> {
    fn take(&mut self, p: &mut Page, turn: usize) -> Result<(), String> {
        let View { w, h, scale, mobile, .. } = self.view;
        let state = p.text("C.host().dataset.state")?;
        if !self.seen.insert((state.clone(), turn)) {
            return Ok(());
        }
        p.freeze(true)?;
        p.ask("(C.root().getAnimations().forEach(a=>{try{a.finish()}catch{}}),C.y=scrollY,1)")?;
        let tall = p.ask("document.scrollingElement.scrollHeight")?.as_u64().unwrap_or(0).min(3000) as u32;
        if tall > h {
            p.b.size(w, tall, scale, mobile)?;
        }
        p.ask("C.frame().then(C.frame).then(()=>1)")?;
        let state: String = state.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
        p.b.shot(&self.dir.join(format!("{:02}-{state}-{w}-{}.png", self.seen.len(), self.name)))?;
        if tall > h {
            p.b.size(w, h, scale, mobile)?;
            p.ask("C.frame().then(()=>(scrollTo({top:C.y,behavior:'instant'}),1))")?;
        }
        p.freeze(false)
    }

    fn told(&self) -> String {
        format!("{} pictures, {} px wide, {}, in {}", self.seen.len(), self.view.w, self.name, self.dir.display())
    }
}

fn shots(b: &mut Browser, site: &Site, play: &Play, w: u32, dark: bool, dir: &Path) -> Result<Report, String> {
    let theme = if dark { "dark" } else { "light" };
    let mobile = w < 500;
    let view = View { scale: 1.5, mobile, dark, ..View::new(w, if mobile { 740 } else { 768 }) };
    let mut p = Page::new(b, &play.applet, view)?;
    p.open(&own_page(site, play, &format!("shots-{w}-{theme}"), &[])?)?;
    let mut s = Shots { dir, view, name: theme.into(), seen: BTreeSet::new() };
    s.take(&mut p, 0)?;
    let end = p.play(play, Way::new(Hand::Mouse), 0..play.steps.len(), &mut |p, i| s.take(p, play.steps[i].results));
    let mut out = Report::default();
    match end {
        End::Done => out.note("screen", "pictures", s.told()),
        End::Fail(why) | End::Stop(why) => out.fail("screen", "pictures", format!("{}. Not all screens are there: {why}", s.told())),
    }
    Ok(out)
}

fn shots_long(b: &mut Browser, site: &Site, play: &Play, dir: &Path) -> Result<Report, String> {
    let view = View { scale: 1.5, ..View::new(screen::WIDTH, screen::HEIGHT) };
    let mut p = Page::new(b, &play.applet, view)?;
    p.open(&own_page(site, play, "shots-long", &[("vocab", (*play.wordy).clone())])?)?;
    let mut s = Shots { dir, view, name: "long".into(), seen: BTreeSet::new() };
    s.take(&mut p, 0)?;
    for n in 0..screen::PRESSES {
        if !p.onward(n)? {
            break;
        }
        s.take(&mut p, n)?;
    }
    let mut out = Report::default();
    out.note("screen", "pictures", s.told());
    Ok(out)
}

#[derive(Default)]
struct Places(Vec<(String, Vec<&'static str>)>);

impl Places {
    fn add(&mut self, text: &str, place: &'static str) {
        match self.0.iter_mut().find(|t| t.0 == text) {
            Some((_, all)) if all.contains(&place) => {}
            Some((_, all)) => all.push(place),
            None => self.0.push((text.into(), vec![place])),
        }
    }
}

fn network(site: &Site, found: &[(Part, Report)], out: &mut Report) {
    let mut foreign = Places::default();
    let mut twice = Places::default();
    let mut lines = Places::default();
    let mut all = 0;
    for (part, r) in found {
        let place = part.group();
        let mut seen = BTreeSet::new();
        for q in &r.log.requests {
            all += 1;
            let inside = ["data:", "blob:", "about:"].iter().any(|s| q.url.starts_with(s));
            if !inside && !site.has(&q.url) {
                foreign.add(&q.url, place);
            }
            if !inside && !q.cached && !seen.insert((&q.load, &q.url)) {
                twice.add(&q.url, place);
            }
        }
        r.log.lines.iter().for_each(|l| lines.add(&l.chars().take(300).collect::<String>(), place));
    }
    let mut judge = |check: &str, good: String, what: &str, Places(bad): Places| {
        if bad.is_empty() {
            out.pass("network", check, good);
        }
        for (b, places) in bad.iter().take(5) {
            out.fail("network", check, format!("{what}: {b} (seen in {})", places.join(", ")));
        }
        if bad.len() > 5 {
            out.fail("network", check, format!("{what}: {} more", bad.len() - 5));
        }
    };
    judge("origin", format!("all {all} requests go to the server of the page"), "a request to another server", foreign);
    judge("twice", "nothing is loaded twice for one page".into(), "loaded twice for one page", twice);
    judge("console", "no error and no warning in the console".into(), "a message in the console", lines);
}

fn join_themes(checks: &mut Vec<Check>) {
    let dark: Vec<String> = checks.iter().filter_map(|c| c.text.strip_suffix(", dark")).map(String::from).collect();
    let mut both = BTreeSet::new();
    for c in checks.iter_mut().filter(|c| c.verdict == Verdict::Fail) {
        if let Some(t) = c.text.strip_suffix(", light").map(String::from).filter(|t| dark.contains(t)) {
            c.text = format!("{t}, light and dark");
            both.insert(format!("{t}, dark"));
        }
    }
    checks.retain(|c| !both.contains(&c.text));
}

fn size(dist: &Path, slug: &str) -> Result<(usize, usize), String> {
    let read = |name: String| {
        let file = dist.join(slug).join(name);
        fs::read(&file).map_err(|e| format!("{}: {e}. Build the applet first", file.display())).and_then(|b| build::gzip(&b))
    };
    Ok((read(format!("{slug}_bg.wasm"))?, read(format!("{slug}.js"))?))
}

#[derive(Serialize)]
struct Row {
    applet: String,
    no: u32,
    pass: bool,
    seconds: BTreeMap<&'static str, f64>,
    groups: BTreeMap<&'static str, &'static str>,
    checks: Vec<Check>,
}

fn finish(s: Subject, o: &Options, site: &Site, dist: &Path) -> Row {
    let mut last = Report::default();
    if o.only.contains(&"network") {
        network(site, &s.found, &mut last);
    }
    if o.only.contains(&"size") {
        if o.play {
            last.skip("size", "bytes", "the size is checked on the release build: leave --play out");
        } else {
            match size(dist, &s.of.slug) {
                Ok((wasm, js)) => {
                    let text = format!("{} bytes after gzip -9: {wasm} for the program and {js} for its loader", wasm + js);
                    if wasm + js < MOST_BYTES {
                        last.pass("size", "bytes", text);
                    } else {
                        last.fail("size", "bytes", format!("{text}. Fewer than {MOST_BYTES} are needed"));
                    }
                }
                Err(e) => last.fail("size", "bytes", e),
            }
        }
    }
    let mut checks: Vec<Check> = s.found.into_iter().flat_map(|f| f.1.checks).chain(last.checks).collect();
    let place = |c: &Check| GROUPS.iter().position(|g| *g == c.group);
    checks.retain(|c| o.only.contains(&c.group) || c.check == "pictures");
    checks.sort_by_key(place);
    join_themes(&mut checks);
    let groups = GROUPS
        .iter()
        .map(|g| {
            let has = |v: Verdict| checks.iter().any(|c| c.group == *g && c.verdict == v);
            let word = match () {
                () if has(Verdict::Fail) => "FAIL",
                () if has(Verdict::Skip) => "part",
                () if has(Verdict::Pass) => "ok",
                () => "-",
            };
            (*g, word)
        })
        .collect();
    let pass = checks.iter().all(|c| c.verdict != Verdict::Fail);
    Row { applet: s.of.slug, no: s.of.no, pass, seconds: s.seconds, groups, checks }
}

fn table(rows: &[Row], only: &[&str]) -> String {
    let wide = rows.iter().map(|r| r.applet.len()).max().unwrap_or(0).max(6);
    let groups: Vec<&str> = GROUPS.into_iter().filter(|g| only.contains(g)).collect();
    let mut t = format!("\n {:>3}  {:<wide$}", "no", "applet");
    groups.iter().for_each(|g| t += &format!("  {g:<8}"));
    t += "  seconds\n";
    for r in rows {
        t += &format!(" {:>3}  {:<wide$}", r.no, r.applet);
        groups.iter().for_each(|g| t += &format!("  {:<8}", r.groups[g]));
        t += &format!("  {:>7.1}\n", r.seconds.values().sum::<f64>());
    }
    for r in rows {
        let told: Vec<&Check> = r.checks.iter().filter(|c| c.verdict != Verdict::Pass).collect();
        if !told.is_empty() {
            t += &format!("\n{}\n", r.applet);
        }
        for c in told {
            let word = match c.verdict {
                Verdict::Fail => "FAIL",
                Verdict::Skip => "not checked",
                _ => "note",
            };
            t += &format!("  {word}  {}, {}: {}\n", c.group, c.check, c.text);
        }
    }
    t + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::browser::Request;

    fn read(args: &str) -> Result<Options, String> {
        options(&args.split_whitespace().map(String::from).collect::<Vec<_>>())
    }

    #[test]
    fn names_and_options_are_told_apart() {
        let o = read("60 --jobs 3 sentence-unjumble --only mouse,size --no-build").expect("good options");
        assert_eq!((o.names.join(" ").as_str(), o.jobs, o.build), ("60 sentence-unjumble", 3, false));
        assert_eq!(o.only, ["mouse", "size"]);
        assert!(!read("").expect("no options").only.contains(&"speed"));
        assert!(read("--speed").expect("good options").only.contains(&"speed"));
        assert_eq!(read("--only=network --speed").expect("good options").only, ["network", "speed"]);
        for bad in ["--fast", "--only colour", "--jobs", "--jobs 0", "--play --speed"] {
            assert!(read(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn requests_and_messages_are_judged() {
        let site = Site::serve(std::env::temp_dir(), 0).expect("a free port");
        let ask = |path: &str, load: &str, cached: bool| Request { url: path.into(), load: load.into(), cached, mime: String::new() };
        let own = site.url("/a.json");
        let judge = |requests: Vec<Request>, lines: Vec<String>| {
            let mut out = Report::default();
            network(&site, &[(Part::Reload, Report { checks: vec![], log: Log { requests, lines } })], &mut out);
            out.checks.into_iter().filter(|c| c.verdict == Verdict::Fail).map(|c| c.check).collect::<Vec<_>>()
        };
        assert!(
            judge(vec![ask(&own, "1", false), ask(&own, "2", false), ask(&own, "2", true), ask("data:,", "2", false)], vec![]).is_empty()
        );
        assert_eq!(judge(vec![ask(&own, "1", false), ask(&own, "1", false)], vec![]), ["twice"]);
        assert_eq!(judge(vec![ask("https://example.com/", "1", false)], vec!["a warning".into()]), ["origin", "console"]);
    }

    #[test]
    fn results_are_counted_in_the_log() {
        let r = json!({"tsumugu:check:shared-log-0001": "{}\n{}\n", "tsumugu:check:smoke": "{}"});
        assert_eq!(results_in(&r), 2);
    }
}
