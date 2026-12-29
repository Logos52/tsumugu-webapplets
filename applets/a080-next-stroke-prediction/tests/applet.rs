use a080_next_stroke_prediction::order::{Ask, asked, questions};
use a080_next_stroke_prediction::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::pad::from_files;
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn glyph(h: &Host) -> Rc<Glyph> {
    h.app().glyph.clone().unwrap()
}
fn spot(g: &Glyph, s: &[usize], ask: Ask) -> [f32; 2] {
    ask.spot(g, s).expect("no place on the canvas picks this choice")
}
fn press(h: &mut Host, right: bool) {
    let (g, ask) = (glyph(h), h.app().ask().unwrap());
    let answer = ask.answer(&g);
    let s = if right { answer } else { ask.choices(&g).into_iter().find(|c| *c != answer).unwrap() };
    let at = spot(&g, &s, ask);
    h.draw("pad", &[at]);
}
fn finish(h: &mut Host) {
    while h.state() != "complete" {
        press(h, true);
    }
}

fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        h.settle(3000.0);
        if n == 1 {
            press(h, false);
            h.wait(300.0);
        }
        finish(h);
        h.wait(600.0);
        h.key("Enter");
    }
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn components_first_then_the_strokes_of_one() {
    let g = from_files("明").unwrap();
    assert_eq!(asked(&g, 0), 0);
    assert_eq!(asked(&g, 1), 1);
    let q = questions(&g, 1);
    assert_eq!(q, [Ask::Component(0), Ask::Stroke(4), Ask::Stroke(5), Ask::Stroke(6)]);
    assert_eq!(q[0].choices(&g), [vec![0, 1, 2, 3], vec![4, 5, 6, 7]]);
    assert_eq!(q[0].why(&g, &[4, 5, 6, 7]), "That one comes later. The left one goes first.");
    let one = from_files("人").unwrap();
    assert_eq!(questions(&one, asked(&one, 3)), [Ask::Stroke(0)]);
}

#[test]
fn a_box_is_started_filled_and_closed() {
    let g = from_files("國").unwrap();
    let q = questions(&g, usize::MAX);
    assert_eq!(q, [Ask::Component(0), Ask::Component(1)]);
    assert_eq!(q[0].answer(&g), [0, 1, 10], "the box is one thing to press");
    assert_eq!(q[0].why(&g, &q[1].answer(&g)), "A box comes first: you start it, fill it, then close it.");
    assert_eq!(q[1].why(&g, &[10]), "The box closes last. Fill it first.");
}

#[test]
fn reasons_say_which_side_goes_first() {
    let first = |c: &str| {
        let g = from_files(c).unwrap();
        let (a, all) = (Ask::Component(0), Ask::Component(0).choices(&g));
        let answer = a.answer(&g);
        let other = all.into_iter().find(|s| *s != answer).unwrap();
        a.why(&g, &other)
    };
    assert_eq!(first("好"), "That one comes later. The left one goes first.");
    assert_eq!(first("早"), "That one comes later. The upper one goes first.");
}

#[test]
fn every_choice_of_every_character_can_be_pressed() {
    let root = ts_kit::host::root().join("packs");
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap();
    let known: BTreeMap<String, ts_kit::packs::StrokeData> = serde_json::from_str(&read("strokes.json")).unwrap();
    let made: BTreeMap<String, String> = serde_json::from_str(&read("strokes/parts.json")).unwrap();
    assert!(known.len() > 200 && made.len() > 1900, "{} and {}", known.len(), made.len());
    let more = |c: &str| serde_json::from_str(&read(&format!("strokes/{:x}.json", c.chars().next().unwrap() as u32))).unwrap();
    let all: BTreeSet<&String> = known.keys().chain(made.keys()).collect();
    for c in all {
        let data = known.get(c).cloned().unwrap_or_else(|| more(c));
        let g = Glyph::made(c, data, made.get(c).map(String::as_str)).unwrap();
        for turn in 0..3 {
            for ask in questions(&g, asked(&g, turn)) {
                let choices = ask.choices(&g);
                assert!(choices.len() > 1, "{}: nothing to choose at {ask:?}", g.c);
                choices.iter().for_each(|s| assert_eq!(ask.nearest(&g, spot(&g, s, ask)).as_ref(), Some(s)));
            }
        }
    }
}

#[test]
fn a_wrong_press_waits_for_the_right_one() {
    let mut h = Host::new();
    h.click("Start");
    let at = h.app().at;
    press(&mut h, false);
    assert_eq!((h.state(), h.app().at), ("mistake", at));
    assert!(h.text().contains("Press the blue one to go on."), "{}", h.text());
    press(&mut h, false);
    assert_eq!(h.app().missed, [at], "one question counts once");
    press(&mut h, true);
    finish(&mut h);
    let r = h.last().clone();
    assert_eq!((r.correct, r.error_type, h.results().len()), (Some(false), Some(ErrorType::Order), 1));
    h.key("Enter");
    finish(&mut h);
    assert_eq!(h.last().correct, Some(true));
}

#[test]
fn the_arrow_keys_go_through_the_choices() {
    let mut h = Host::new();
    h.click("Start");
    let (g, ask) = (glyph(&h), h.app().ask().unwrap());
    let to = ask.choices(&g).iter().position(|s| *s == ask.answer(&g)).unwrap();
    for _ in 0..=to {
        h.key("ArrowRight");
    }
    assert_eq!(h.app().at, 0);
    h.key("Enter");
    assert_eq!((h.app().at, h.app().missed.len()), (1, 0));
    let at = h.app().at;
    h.reload();
    assert_eq!(h.app().at, at, "a reload keeps the place");
}
