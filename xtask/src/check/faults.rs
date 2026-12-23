use super::play::{Hand, Play};
use super::{Part, Report, Verdict, network, one};
use crate::browser::{Browser, Site};
use crate::build;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

const LIGHT: Part = Part::Screen { dark: false };
const DARK: Part = Part::Screen { dark: true };
const MOUSE: Part = Part::Play(Hand::Mouse);

struct Planted {
    fault: &'static str,
    part: Part,
    group: &'static str,
    check: &'static str,
    at_the_start: bool,
}

const fn at_start(fault: &'static str, part: Part, group: &'static str, check: &'static str) -> Planted {
    Planted { fault, part, group, check, at_the_start: true }
}
const fn later(fault: &'static str, part: Part, group: &'static str, check: &'static str) -> Planted {
    Planted { fault, part, group, check, at_the_start: false }
}

const PLANTED: [Planted; 30] = [
    at_start("small", LIGHT, "screen", "size"),
    at_start("grey", LIGHT, "screen", "contrast"),
    at_start("icon", LIGHT, "screen", "contrast"),
    at_start("edge", LIGHT, "screen", "contrast"),
    at_start("unnamed", LIGHT, "screen", "names"),
    at_start("wide", LIGHT, "screen", "width"),
    at_start("cut", LIGHT, "screen", "cut"),
    at_start("overlap", LIGHT, "screen", "overlap"),
    at_start("covered", LIGHT, "screen", "covered"),
    at_start("ring", LIGHT, "screen", "focus"),
    at_start("order", LIGHT, "screen", "order"),
    at_start("lang", LIGHT, "screen", "language"),
    at_start("word", LIGHT, "screen", "dictionary"),
    at_start("moving", DARK, "screen", "motion"),
    at_start("long", Part::Roam { seed: 0 }, "screen", "cut"),
    later("canvas", DARK, "screen", "motion"),
    later("tab", Part::Play(Hand::Keys), "keyboard", "steps"),
    later("touch", Part::Play(Hand::Touch), "touch", "steps"),
    later("crash", MOUSE, "mouse", "steps"),
    later("bank", MOUSE, "mouse", "steps"),
    later("result", MOUSE, "mouse", "steps"),
    later("late", Part::Offline, "offline", "steps"),
    later("unloaded", Part::Offline, "offline", "recordings"),
    later("forget", Part::Reload, "reload", "records"),
    at_start("foreign", MOUSE, "network", "origin"),
    at_start("console", MOUSE, "network", "console"),
    at_start("twice", MOUSE, "network", "twice"),
    later("outside", Part::Embed, "embed", "styles out"),
    later("ready", Part::Embed, "embed", "ready"),
    later("slow", Part::Speed, "speed", "P2 response"),
];

const JANK: Planted = later("jank", Part::Speed, "speed", "P1 frames");

const CLEAN: [Part; 12] = [
    Part::Embed,
    MOUSE,
    Part::Play(Hand::Touch),
    Part::Play(Hand::Keys),
    LIGHT,
    DARK,
    Part::Desktop,
    Part::Roam { seed: 0 },
    Part::Roam { seed: 1 },
    Part::Offline,
    Part::Reload,
    Part::Speed,
];

struct Job {
    planted: Option<&'static Planted>,
    part: Part,
}

pub fn faults(root: &Path, jobs: usize) -> Result<(), String> {
    build::build(root, &["smoke".to_string()])?;
    let dist = build::dist(root);
    let of = build::chosen(root, &["smoke".to_string()])?.remove(0);
    let play = Play::read(&of.dir, "play", &dist)?;
    let out = root.join("target/check/faults");
    let clean = CLEAN.iter().map(|p| Job { planted: None, part: *p });
    let planted = PLANTED.iter().chain([&JANK]).map(|p| Job { planted: Some(p), part: p.part });
    let (timed, plain): (Vec<Job>, Vec<Job>) = clean.chain(planted).partition(|j| j.part == Part::Speed);
    let (timed, alone): (Vec<Job>, Vec<Job>) = timed.into_iter().partition(|j| j.planted.is_some());
    let bad = Mutex::new(vec![]);
    for (list, jobs) in [(plain, jobs), (timed, 2), (alone, 1)] {
        let next = AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..jobs.min(list.len()) {
                s.spawn(|| {
                    let mut browser = None;
                    while let Some(j) = list.get(next.fetch_add(1, Ordering::Relaxed)) {
                        if let Err(e) = proved(&mut browser, &play, j, &dist, &out) {
                            bad.lock().unwrap_or_else(PoisonError::into_inner).push(e);
                        }
                    }
                });
            }
        });
    }
    let bad = bad.into_inner().unwrap_or_else(PoisonError::into_inner);
    if bad.is_empty() {
        println!("The applet without a fault passes, and all {} planted faults are reported.", PLANTED.len() + 1);
        return Ok(());
    }
    Err(format!("the check itself has {} gaps:\n- {}", bad.len(), bad.join("\n- ")))
}

fn proved(browser: &mut Option<Browser>, play: &Play, job: &Job, dist: &Path, out: &Path) -> Result<(), String> {
    let name = job.planted.map_or("no fault", |p| p.fault);
    let site = Site::with_short_sounds(dist.to_path_buf())?;
    let play = match job.planted {
        Some(p) => play.with_fault(p.fault, p.at_the_start),
        None => play.clone(),
    };
    let mut b = browser.take().map_or_else(Browser::launch, Ok)?;
    let mut report = one(&mut b, &site, &play, job.part, out).unwrap_or_else(|e| {
        let mut r = Report::default();
        r.fail(job.part.group(), "run", e);
        r
    });
    if b.alive() {
        *browser = Some(b);
    }
    let mut last = Report::default();
    network(&site, &[(job.part, Report { checks: vec![], log: std::mem::take(&mut report.log) })], &mut last);
    let fails: Vec<_> = report.checks.iter().chain(&last.checks).filter(|c| c.verdict == Verdict::Fail).collect();
    let list = || fails.iter().map(|c| format!("{}, {}: {}", c.group, c.check, c.text)).collect::<Vec<_>>().join("; ");
    match job.planted {
        None if fails.is_empty() => Ok(()),
        None => Err(format!("{name}, {}: {}", job.part.group(), list())),
        Some(p) if fails.iter().any(|c| c.group == p.group && c.check == p.check) => Ok(()),
        Some(p) => Err(format!("{name} is not reported under {}, {}. Found instead: {}", p.group, p.check, list())),
    }
}
