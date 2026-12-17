//! Measures how an applet runs on a slow phone.

use super::Report;
use super::page::{Page, View, own_page};
use super::play::{End, Hand, Play, Way};
use crate::browser::{Browser, Site};
use serde::Deserialize;
use serde_json::json;

/// Records the time of every frame and every long task.
const METER: &str = r#"(() => {
const C = window.__c, frames = [], long = [];
let last = 0;
const step = t => { if (last) frames.push([last, t]); last = t; requestAnimationFrame(step); };
requestAnimationFrame(step);
new PerformanceObserver(l => { for (const e of l.getEntries()) long.push([e.startTime, e.duration]); }).observe({type: 'longtask', buffered: true});
C.meter = skip => {
  const from = performance.getEntriesByType('navigation')[0].loadEventEnd + skip;
  return {
    frames: frames.filter(f => f[0] >= from).map(f => f[1] - f[0]),
    long: long.filter(l => l[0] >= from).map(l => l[1]),
    probe: (C.host().probe || []).filter(p => p.at >= from).map(p => [p.kind, p.shown - p.at]),
    has: Array.isArray(C.host().probe),
  };
};
})()"#;

/// What one session gave, in milliseconds.
#[derive(Debug, Default, Deserialize)]
struct Meter {
    frames: Vec<f64>,
    long: Vec<f64>,
    probe: Vec<(String, f64)>,
    /// The element has the property `probe`.
    has: bool,
}

/// A frame of 16.7 ms. The browser rounds the times of frames, so a little more is accepted.
const FRAME: f64 = 17.5;
const SLOW_FRAME: f64 = 33.4;
const LONG_TASK: f64 = 50.0;
const RESPONSE: f64 = 50.0;
/// Time after each load that does not count.
const START_UP: u32 = 1500;
const SESSION: f64 = 30_000.0;
const INPUTS: usize = 20;
/// A short recording is repeated until there is enough to judge, at most this many times.
const ROUNDS: usize = 30;

/// Plays the applet at the pace of a person, on a processor four times slower than this one.
pub fn speed(b: &mut Browser, site: &Site, play: &Play) -> Result<Report, String> {
    let mut out = Report::default();
    let before = load_average();
    let view = View { mobile: true, clock: false, ..View::new(360, 740) };
    let mut p = Page::new(b, &play.applet, view)?;
    p.b.before(METER)?;
    p.b.call("Emulation.setCPUThrottlingRate", json!({ "rate": 4 }))?;
    let url = own_page(site, play, "speed", &[("probe", true.into())])?;
    let mut all = Meter::default();
    let mut rounds = 0;
    while rounds < ROUNDS && (all.frames.iter().sum::<f64>() < SESSION || all.probe.len() < INPUTS) {
        // Each round starts like the recording: with nothing saved.
        p.b.call("Storage.clearDataForOrigin", json!({ "origin": site.url(""), "storageTypes": "local_storage" }))?;
        p.b.call("Page.navigate", json!({ "url": "about:blank" }))?;
        p.open(&url)?;
        let end = p.play(play, Way { human: true, ..Way::new(Hand::Touch) }, 0..play.steps.len(), &mut |_, _| Ok(()));
        let m: Meter = serde_json::from_value(p.ask(&format!("C.meter({START_UP})"))?).map_err(|e| e.to_string())?;
        all.frames.extend(m.frames);
        all.long.extend(m.long);
        all.probe.extend(m.probe);
        all.has |= m.has;
        rounds += 1;
        match end {
            End::Done => {}
            End::Fail(why) => {
                out.fail("speed", "steps", format!("with a processor four times slower: {why}"));
                break;
            }
            End::Stop(why) if rounds == 1 => out.skip("speed", "steps", why),
            End::Stop(_) => {}
        }
    }
    out.log = p.b.log();
    judge(&all, rounds, &mut out);
    let busy = before.into_iter().chain(load_average()).fold(0.0, f64::max);
    if busy > 6.0 {
        let text = format!("the load average of this computer was {busy:.1}, above 6, so the times may be worse than they are on a quiet one");
        out.note("speed", "computer", text);
    } else {
        out.pass("speed", "computer", format!("the load average of this computer was {busy:.1}"));
    }
    Ok(out)
}

fn judge(m: &Meter, rounds: usize, out: &mut Report) {
    let seconds = m.frames.iter().sum::<f64>() / 1000.0;
    if seconds * 1000.0 < SESSION {
        out.fail("speed", "session", format!("only {seconds:.1} seconds were measured in {rounds} rounds, and 30 are needed"));
    }
    let n = m.frames.len().max(1) as f64;
    let good = m.frames.iter().filter(|f| **f <= FRAME).count() as f64 / n * 100.0;
    let worst = m.frames.iter().copied().fold(0.0, f64::max);
    let late = m.frames.iter().filter(|f| **f > SLOW_FRAME).count();
    let facts = format!("{good:.1}% of {} frames took at most 16.7 ms (up to {FRAME} is accepted, because the browser rounds), over {seconds:.0} s in {rounds} rounds", m.frames.len());
    if good >= 95.0 {
        out.pass("speed", "P1 frames", facts);
    } else {
        out.fail("speed", "P1 frames", format!("{facts}, and 95% are needed"));
    }
    if late == 0 {
        out.pass("speed", "P4 worst frame", format!("the worst frame took {worst:.1} ms"));
    } else {
        let text = format!("{late} frames took more than {SLOW_FRAME} ms, the worst one {worst:.1} ms");
        out.fail("speed", "P4 worst frame", text);
    }
    let tasks = m.long.iter().filter(|t| **t > LONG_TASK).count();
    let worst = m.long.iter().copied().fold(0.0, f64::max);
    if tasks == 0 {
        out.pass("speed", "P4 long tasks", "no task took more than 50 ms");
    } else {
        out.fail("speed", "P4 long tasks", format!("{tasks} tasks took more than 50 ms, the worst one {worst:.0} ms"));
    }
    if !m.has {
        out.fail("speed", "P2 response", "the element has no property \"probe\", although the configuration has \"probe\": true");
        return;
    }
    let mut times: Vec<&(String, f64)> = m.probe.iter().collect();
    times.sort_by(|a, b| a.1.total_cmp(&b.1));
    let Some((kind, worst)) = times.last() else {
        out.fail("speed", "P2 response", format!("no input changed the screen in {rounds} rounds, and {INPUTS} are needed"));
        return;
    };
    let facts = format!("{} inputs: median {:.0} ms, worst {worst:.0} ms ({kind})", times.len(), times[times.len() / 2].1);
    if times.len() < INPUTS {
        out.fail("speed", "P2 response", format!("{facts}. At least {INPUTS} inputs that change the screen are needed"));
    } else if *worst >= RESPONSE {
        let slow = times.iter().filter(|t| t.1 >= RESPONSE).count();
        out.fail("speed", "P2 response", format!("{facts}. {slow} of them took 50 ms or more from the input to the changed frame"));
    } else {
        out.pass("speed", "P2 response", facts);
    }
}

/// The average number of programs that wanted a processor in the last minute.
fn load_average() -> Option<f64> {
    let text = std::fs::read_to_string("/proc/loadavg").ok().or_else(|| {
        let o = std::process::Command::new("sysctl").args(["-n", "vm.loadavg"]).output().ok()?;
        Some(String::from_utf8_lossy(&o.stdout).trim_start_matches(['{', ' ']).to_string())
    })?;
    text.split_whitespace().next()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::Verdict;

    fn verdicts(m: &Meter) -> Vec<(String, Verdict)> {
        let mut out = Report::default();
        judge(m, 1, &mut out);
        out.checks.into_iter().map(|c| (c.check, c.verdict)).collect()
    }

    #[test]
    fn a_smooth_session_passes() {
        let m = Meter { frames: vec![16.7; 2000], long: vec![], probe: vec![("click".into(), 20.0); 20], has: true };
        assert!(verdicts(&m).iter().all(|v| v.1 == Verdict::Pass), "{:?}", verdicts(&m));
    }

    #[test]
    fn each_limit_is_kept() {
        let mut frames = vec![16.7; 1900];
        frames.extend(vec![20.0; 101]);
        frames.push(33.5);
        let mut probe = vec![("click".to_string(), 20.0); 19];
        probe.push(("key".into(), 50.0));
        let m = Meter { frames, long: vec![51.0], probe, has: true };
        assert!(verdicts(&m).iter().all(|v| v.1 == Verdict::Fail), "{:?}", verdicts(&m));
        let few = Meter { frames: vec![16.7; 100], long: vec![], probe: vec![("click".into(), 20.0); 19], has: true };
        let bad: Vec<_> = verdicts(&few).into_iter().filter(|v| v.1 == Verdict::Fail).map(|v| v.0).collect();
        assert_eq!(bad, ["session", "P2 response"]);
    }
}
