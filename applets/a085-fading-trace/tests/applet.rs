use a085_fading_trace::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::pad::full;
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn quiz(h: &Host) -> &Quiz {
    h.app().quiz.as_ref().unwrap()
}
fn write_one(h: &mut Host) {
    let (g, i) = (quiz(h).glyph.clone(), quiz(h).next());
    let pts: Vec<[f32; 2]> = g.median(i).iter().map(|p| full().apply(*p)).collect();
    h.draw("pad", &pts);
}
fn write_pass(h: &mut Host) {
    for _ in quiz(h).next()..quiz(h).glyph.count() {
        write_one(h);
    }
}
fn wrong(h: &mut Host) {
    h.draw("pad", &[[20.0, 1000.0], [60.0, 1004.0], [110.0, 996.0]]);
}
fn finish(h: &mut Host) {
    while h.state() != "complete" {
        write_pass(h);
    }
}
fn strengths(h: &Host) -> Vec<f32> {
    let faint = |d: &Draw| if let Draw::Path { alpha, .. } = d { Some(*alpha) } else { None };
    h.canvas("pad").ops.iter().filter_map(faint).collect()
}

fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        h.settle(3000.0);
        if n == 1 {
            write_pass(h);
            wrong(h);
            wrong(h);
            h.wait(1500.0);
        }
        finish(h);
        h.wait(300.0);
        h.key("Enter");
    }
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn the_model_gets_fainter_and_is_gone_the_third_time() {
    let mut h = Host::new();
    h.click("Start");
    h.wait(1000.0);
    let mut last = 1.0;
    for state in ["tracing", "faint"] {
        assert_eq!(h.state(), state);
        let now = strengths(&h);
        assert_eq!(now.len(), quiz(&h).glyph.count(), "the whole model is there");
        let least = now.iter().copied().fold(1.0, f32::min);
        assert!(least < last, "{least} is not fainter than {last}");
        last = least;
        write_pass(&mut h);
        h.wait(1000.0);
    }
    assert_eq!(h.state(), "alone");
    assert!(strengths(&h).is_empty(), "nothing of the model is left");
    let c = h.app().item().c.clone();
    assert!(!h.text().contains(&c), "{c} is on the screen: {}", h.text());
    assert!(h.results().is_empty(), "tracing is not graded");
    write_pass(&mut h);
    let r = h.last().clone();
    assert_eq!((r.correct, h.results().len()), (Some(true), 1));
    assert_eq!(r.detail.as_ref().unwrap()["passes"], json!(3));
}

#[test]
fn a_pass_that_goes_badly_brings_the_model_back_at_most_twice() {
    let mut h = Host::new();
    h.click("Start");
    write_pass(&mut h);
    let bad = |h: &mut Host| {
        wrong(h);
        wrong(h);
        write_pass(h);
    };
    assert_eq!(h.app().pass, 1);
    bad(&mut h);
    assert_eq!((h.app().pass, h.app().back), (0, 1));
    assert!(h.text().contains("The model is back for one more pass."), "{}", h.text());
    write_pass(&mut h);
    write_pass(&mut h);
    assert_eq!(h.app().pass, 2);
    bad(&mut h);
    assert_eq!((h.app().pass, h.app().back), (1, 2));
    write_pass(&mut h);
    bad(&mut h);
    assert_eq!(h.state(), "complete", "the third time the character ends");
    assert_eq!(h.last().correct, Some(false), "a stroke had to be shown");
    assert_eq!(h.last().detail.as_ref().unwrap()["passes"], json!(7));
}

#[test]
fn a_reload_keeps_the_pass_and_its_strokes() {
    let mut h = Host::new();
    h.click("Start");
    write_pass(&mut h);
    write_one(&mut h);
    let (c, pass, next) = (h.app().item().c.clone(), h.app().pass, quiz(&h).next());
    h.reload();
    assert_eq!((h.app().item().c.clone(), h.app().pass, quiz(&h).next()), (c, pass, next));
}
