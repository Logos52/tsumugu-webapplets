use a077_stroke_order_trace::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::pad::full;
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn quiz(h: &Host) -> &Quiz {
    h.app().quiz.as_ref().unwrap()
}
fn stroke(h: &Host, i: usize) -> Vec<[f32; 2]> {
    quiz(h).glyph.median(i).iter().map(|p| full().apply(*p)).collect()
}
fn trace_one(h: &mut Host) {
    let pts = stroke(h, quiz(h).next());
    h.draw("pad", &pts);
}
fn trace_rest(h: &mut Host) {
    while h.state() != "complete" {
        trace_one(h);
    }
}
fn wrong(h: &mut Host) {
    h.draw("pad", &[[20.0, 1000.0], [60.0, 1004.0], [110.0, 996.0]]);
}

fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        h.wait(1200.0);
        h.click("Trace it");
        if n == 1 {
            wrong(h);
            h.wait(500.0);
        }
        trace_rest(h);
        h.wait(300.0);
        h.key("Enter");
    }
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}
