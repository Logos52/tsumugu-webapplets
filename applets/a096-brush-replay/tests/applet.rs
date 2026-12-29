use a096_brush_replay::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::pad::full;
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn write_one(h: &mut Host) {
    let q = h.app().quiz.as_ref().unwrap();
    let pts: Vec<Pt> = q.glyph.median(q.next()).iter().map(|p| full().apply(*p)).collect();
    h.draw("pad", &pts);
}
fn wrong(h: &mut Host) {
    h.draw("pad", &[[20.0, 1000.0], [60.0, 1004.0], [110.0, 996.0]]);
}
fn write_rest(h: &mut Host) {
    while h.state() != "complete" {
        write_one(h);
    }
}
fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        if n == 1 {
            wrong(h);
            h.click("Show it again");
        }
        if n == 2 {
            (0..3).for_each(|_| wrong(h));
            h.click("Write it for me");
        }
        write_rest(h);
        h.wait(300.0);
        h.key("Enter");
    }
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn the_brush_shows_each_stroke_before_it_is_written() {
    let mut h = Host::new();
    h.click("Start");
    let all = h.app().quiz.as_ref().unwrap().glyph.count();
    for i in 0..all {
        let b = h.app().brush.as_ref().unwrap();
        assert_eq!((b.stroke, b.playing()), (i, true));
        h.wait(6000.0);
        assert!(!h.app().brush.as_ref().unwrap().playing());
        write_one(&mut h);
    }
    assert_eq!(h.state(), "complete");
    assert_eq!(h.app().quiz.as_ref().unwrap().pad.strokes.len(), all, "the ink stays as it was written");
}

#[test]
fn a_thick_place_of_the_model_is_pressed_harder() {
    let g = ts_kit::pad::from_files("永").unwrap();
    let mut b = ts_kit::brushwork::Brush::new(g);
    b.play(4, 0.0, false);
    assert!(b.pressing(0.75) > 1.8 * b.pressing(0.15), "{} {}", b.pressing(0.75), b.pressing(0.15));
    assert!(b.pressing(0.75) > 2.0 * b.pressing(1.0));
}
