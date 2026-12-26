use super::Report;
use super::page::{Page, View, own_page};
use super::play::{End, Hand, Play, Way};
use crate::browser::{Browser, Site};
use serde::Deserialize;
use serde_json::json;

const METER: &str = r#"(() => {
const C = window.__c, frames = [], long = [];
let last = 0;
const step = t => { if (last) frames.push([last, t]); last = t; requestAnimationFrame(step); };
requestAnimationFrame(step);
new PerformanceObserver(l => { for (const e of l.getEntries()) long.push([e.startTime, e.duration]); }).observe({type: 'longtask', buffered: true});
C.meter = skip => {
  const from = performance.getEntriesByType('navigation')[0].loadEventEnd + skip;
  // The sound system opens while the first screen loads. After the first press it would hold that press up.
  const opened = performance.getEntriesByName('tsumugu:open-sound');
  const pressed = Math.min(...(C.host().probe || []).map(p => p.at));
  const play = a => a >= from;
  return {
    sound: opened.map(o => o.duration),
    late_sound: opened.some(o => o.startTime >= pressed),
    heard: performance.getEntriesByName('tsumugu:sound').filter(e => e.startTime >= from).map(e => e.duration),
    frames: frames.filter(f => play(f[0])).map(f => f[1] - f[0]),
    long: long.filter(l => play(l[0])).map(l => l[1]),
    probe: (C.host().probe || []).map(p => [p.kind, p.shown - p.at]),
    has: Array.isArray(C.host().probe),
  };
};
})()"#;

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Meter {
    sound: Vec<f64>,
    late_sound: bool,
    heard: Vec<f64>,
    frames: Vec<f64>,
    long: Vec<f64>,
    probe: Vec<(String, f64)>,
    has: bool,
}

const FRAME: f64 = 17.5;
const SLOW_FRAME: f64 = 33.4;
const LONG_TASK: f64 = 50.0;
const RESPONSE: f64 = 50.0;
const START_UP: u32 = 1500;
const SESSION: f64 = 30_000.0;
const INPUTS: usize = 20;
const ROUNDS: usize = 30;
const CERTAIN: usize = 3;

impl Meter {
    fn is_slow(&self) -> bool {
        self.late() + self.long_tasks() > 0 || self.probe.iter().any(|p| p.1 >= RESPONSE)
    }
    fn late(&self) -> usize {
        self.frames.iter().filter(|f| **f > SLOW_FRAME).count()
    }
    fn long_tasks(&self) -> usize {
        self.long.iter().filter(|t| **t > LONG_TASK).count()
    }
}

pub fn speed(b: &mut Browser, site: &Site, play: &Play) -> Result<Report, String> {
    let mut out = Report::default();
    let before = load_average();
    let view = View { mobile: true, clock: false, ..View::new(360, 740) };
    let mut p = Page::new(b, &play.applet, view)?;
    p.b.before(METER)?;
    p.b.call("Emulation.setCPUThrottlingRate", json!({ "rate": 4 }))?;
    let mut rounds: Vec<Meter> = vec![];
    while rounds.len() < ROUNDS
        && (time(&rounds) < SESSION
            || rounds.iter().map(|m| m.probe.len()).sum::<usize>() < INPUTS
            || rounds.len() < CERTAIN && rounds.iter().any(Meter::is_slow))
    {
        let n = rounds.len();
        let learner = format!("round-{n}");
        p.open(&own_page(site, play, &format!("speed-{n}"), &[("probe", true.into()), ("learnerId", learner.into())])?)?;
        let end = p.play(play, Way { human: true, ..Way::new(Hand::Touch) }, 0..play.steps.len(), &mut |_, _| Ok(()));
        rounds.push(serde_json::from_value(p.ask(&format!("C.meter({START_UP})"))?).map_err(|e| e.to_string())?);
        match end {
            End::Done => {}
            End::Fail(why) => {
                out.fail("speed", "steps", format!("with a processor four times slower: {why}"));
                break;
            }
            End::Stop(why) if n == 0 => out.skip("speed", "steps", why),
            End::Stop(_) => {}
        }
    }
    out.log = p.b.log();
    judge(&rounds, &mut out);
    if let Some(ms) = rounds.iter().flat_map(|m| &m.sound).copied().max_by(f64::total_cmp) {
        let text = format!("opening the sound system of the browser took up to {ms:.0} ms");
        if rounds.iter().any(|m| m.late_sound) {
            out.fail("speed", "sound", format!("{text}, and it opened during or after the first press"));
        } else {
            out.pass("speed", "sound", format!("{text}, before the first press"));
        }
    }
    let busy = before.into_iter().chain(load_average()).fold(0.0, f64::max);
    if busy > 6.0 {
        let text =
            format!("the load average of this computer was {busy:.1}, above 6, so the times may be worse than they are on a quiet one");
        out.note("speed", "computer", text);
    } else {
        out.pass("speed", "computer", format!("the load average of this computer was {busy:.1}"));
    }
    Ok(out)
}

fn time(rounds: &[Meter]) -> f64 {
    rounds.iter().flat_map(|m| &m.frames).sum()
}

fn come_back(rounds: &[Meter], bad: impl Fn(&Meter) -> usize) -> bool {
    2 * rounds.iter().filter(|m| bad(m) > 0).count() > rounds.len()
}

fn slow_steps(rounds: &[Meter]) -> Vec<(&str, f64)> {
    let n = rounds.iter().map(|m| m.probe.len()).max().unwrap_or(0);
    let same = rounds.iter().all(|m| m.probe.len() == n);
    let slow = |m: &Meter| m.probe.iter().filter(|p| p.1 >= RESPONSE).count();
    if !same {
        let all = rounds.iter().flat_map(|m| &m.probe).filter(|p| p.1 >= RESPONSE);
        return if come_back(rounds, slow) { all.map(|p| (p.0.as_str(), p.1)).collect() } else { vec![] };
    }
    let typical = |i: usize| {
        let mut times: Vec<f64> = rounds.iter().map(|m| m.probe[i].1).collect();
        times.sort_by(f64::total_cmp);
        (rounds[0].probe[i].0.as_str(), times[(times.len() - 1) / 2])
    };
    (0..n).map(typical).filter(|t| t.1 >= RESPONSE).collect()
}

fn judge_sound(rounds: &[Meter], out: &mut Report) {
    let all: Vec<f64> = rounds.iter().flat_map(|m| m.heard.iter().copied()).collect();
    if all.is_empty() {
        return;
    }
    let late = |m: &Meter| m.heard.iter().filter(|t| **t >= RESPONSE).count();
    let mut sorted = all.clone();
    sorted.sort_by(f64::total_cmp);
    let (half, worst) = (sorted[sorted.len() / 2], sorted[sorted.len() - 1]);
    let text = format!("{} sounds began after a press: median {half:.0} ms, worst {worst:.0} ms", all.len());
    match all.iter().filter(|t| **t >= RESPONSE).count() {
        0 => out.pass("speed", "P3 sound", text),
        _ if come_back(rounds, late) => out.fail("speed", "P3 sound", format!("{text}, and less than {RESPONSE:.0} ms is needed")),
        _ => out.note("speed", "P3 sound", text),
    }
}

fn judge(rounds: &[Meter], out: &mut Report) {
    judge_sound(rounds, out);
    let n = rounds.len();
    let seconds = time(rounds) / 1000.0;
    if seconds * 1000.0 < SESSION {
        out.fail("speed", "session", format!("only {seconds:.1} seconds were measured in {n} rounds, and 30 are needed"));
    }
    let frames: Vec<f64> = rounds.iter().flat_map(|m| m.frames.iter().copied()).collect();
    let good = frames.iter().filter(|f| **f <= FRAME).count() as f64 / frames.len().max(1) as f64 * 100.0;
    let facts = format!(
        "{good:.1}% of {} frames took at most 16.7 ms (up to {FRAME} is accepted, because the browser rounds), over {seconds:.0} s in {n} rounds",
        frames.len()
    );
    if good >= 95.0 {
        out.pass("speed", "P1 frames", facts);
    } else {
        out.fail("speed", "P1 frames", format!("{facts}, and 95% are needed"));
    }
    let in_rounds = |bad: fn(&Meter) -> usize| format!("in {} of {n} rounds", rounds.iter().filter(|m| bad(m) > 0).count());
    let worst = frames.iter().copied().fold(0.0, f64::max);
    let late: usize = rounds.iter().map(Meter::late).sum();
    let text = format!("{late} frames took more than {SLOW_FRAME} ms, the worst one {worst:.1} ms, {}", in_rounds(Meter::late));
    match late {
        0 => out.pass("speed", "P4 worst frame", format!("the worst frame took {worst:.1} ms")),
        _ if come_back(rounds, Meter::late) => out.fail("speed", "P4 worst frame", text),
        _ => out.note("speed", "P4 worst frame", text),
    }
    let tasks: usize = rounds.iter().map(Meter::long_tasks).sum();
    let worst = rounds.iter().flat_map(|m| &m.long).copied().fold(0.0, f64::max);
    let text = format!("{tasks} tasks took more than 50 ms, the worst one {worst:.0} ms, {}", in_rounds(Meter::long_tasks));
    match tasks {
        0 => out.pass("speed", "P4 long tasks", "no task took more than 50 ms"),
        _ if come_back(rounds, Meter::long_tasks) => out.fail("speed", "P4 long tasks", text),
        _ => out.note("speed", "P4 long tasks", text),
    }
    if !rounds.iter().any(|m| m.has) {
        out.fail("speed", "P2 response", "the element has no property \"probe\", although the configuration has \"probe\": true");
        return;
    }
    let mut times: Vec<&(String, f64)> = rounds.iter().flat_map(|m| &m.probe).collect();
    times.sort_by(|a, b| a.1.total_cmp(&b.1));
    let Some((kind, worst)) = times.last() else {
        out.fail("speed", "P2 response", format!("no input changed the screen in {n} rounds, and {INPUTS} are needed"));
        return;
    };
    let facts = format!("{} inputs: median {:.0} ms, worst {worst:.0} ms ({kind})", times.len(), times[times.len() / 2].1);
    let slow = slow_steps(rounds);
    if times.len() < INPUTS {
        out.fail("speed", "P2 response", format!("{facts}. At least {INPUTS} inputs that change the screen are needed"));
    } else if !slow.is_empty() {
        let list = slow.iter().map(|(kind, ms)| format!("{kind} {ms:.0} ms")).collect::<Vec<_>>().join(", ");
        out.fail("speed", "P2 response", format!("{facts}. These took 50 ms or more in most of the {n} rounds: {list}"));
    } else if *worst >= RESPONSE {
        out.note("speed", "P2 response", format!("{facts}. The same input was quicker than 50 ms in most of the {n} rounds"));
    } else {
        out.pass("speed", "P2 response", facts);
    }
}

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

    fn verdicts(rounds: &[Meter]) -> Vec<(String, Verdict)> {
        let mut out = Report::default();
        judge(rounds, &mut out);
        out.checks.into_iter().map(|c| (c.check, c.verdict)).collect()
    }

    fn smooth() -> Meter {
        Meter { frames: vec![16.7; 2000], probe: vec![("click".into(), 20.0); 20], has: true, ..Meter::default() }
    }

    fn rough() -> Meter {
        let mut m = Meter { long: vec![51.0], ..smooth() };
        m.frames.push(33.5);
        m.probe[19] = ("key".into(), 50.0);
        m
    }

    #[test]
    fn a_smooth_session_passes() {
        let v = verdicts(&[smooth()]);
        assert!(v.iter().all(|v| v.1 == Verdict::Pass), "{v:?}");
    }

    #[test]
    fn each_limit_is_kept() {
        let mut m = rough();
        m.frames.truncate(1900);
        m.frames.extend(vec![20.0; 101]);
        m.frames.push(33.5);
        let v = verdicts(&[m]);
        assert!(v.iter().all(|v| v.1 == Verdict::Fail), "{v:?}");
        let few = Meter { frames: vec![16.7; 100], probe: vec![("click".into(), 20.0); 19], has: true, ..Meter::default() };
        let bad: Vec<_> = verdicts(&[few]).into_iter().filter(|v| v.1 == Verdict::Fail).map(|v| v.0).collect();
        assert_eq!(bad, ["session", "P2 response"]);
    }

    #[test]
    fn what_does_not_come_back_is_a_note() {
        let once = verdicts(&[smooth(), rough(), smooth()]);
        assert!(once.iter().all(|v| v.1 != Verdict::Fail), "{once:?}");
        assert_eq!(once.iter().filter(|v| v.1 == Verdict::Note).count(), 3);
        let often = verdicts(&[smooth(), rough(), rough()]);
        assert_eq!(often.iter().filter(|v| v.1 == Verdict::Fail).count(), 3);
        let mut other = rough();
        other.probe.swap(3, 19);
        let elsewhere = verdicts(&[smooth(), rough(), other]);
        assert!(elsewhere.contains(&("P2 response".into(), Verdict::Note)), "{elsewhere:?}");
    }
}
