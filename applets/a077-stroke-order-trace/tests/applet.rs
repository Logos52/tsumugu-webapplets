use a077_stroke_order_trace::*;
use ts_kit::host::{TestHost, all, shared_checks};
use ts_kit::ink::brush::{StrokeKind, classify};
use ts_kit::ink::geom;
use ts_kit::pad::full;
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn quiz(h: &Host) -> &Quiz {
    h.app().quiz.as_ref().unwrap()
}
fn player(h: &Host) -> &Player {
    h.app().player.as_ref().unwrap()
}
fn glyph(h: &Host, c: &str) -> Rc<Glyph> {
    Glyphs::new(&h.env()).unwrap().get(c).unwrap()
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
fn round(h: &mut Host, mut each: impl FnMut(&mut Host)) {
    while h.state() != "done" {
        h.click("Trace it");
        each(h);
        trace_rest(h);
        h.wait(300.0);
        h.key("Enter");
    }
}
fn drawn(h: &Host) -> Vec<Draw> {
    let view = h.view();
    let list = all(&view);
    let of = list.iter().filter_map(|(_, e)| e.canvas.as_ref()).find(|c| c.w == c.h).expect("no canvas");
    of.ops.to_vec()
}
fn strokes_in(h: &Host, of: Ink) -> usize {
    drawn(h).iter().filter(|d| matches!(d, Draw::Path { fill: Some(i), .. } if *i == of)).count()
}
fn reading(h: &Host) -> String {
    fn letters<M>(n: &Node<M>, out: &mut String) {
        match n {
            Node::Text(t) => out.push_str(t),
            Node::El(e) => e.kids.iter().for_each(|k| letters(k, out)),
            Node::Empty => {}
        }
    }
    let (view, mut out) = (h.view(), String::new());
    let list = all(&view);
    let cell = list.iter().find(|(_, e)| e.class == "cellbox pin").expect("no cell with pinyin").1;
    letters(&cell.kids[0], &mut out);
    out
}
fn mistakes(r: &AppletResult) -> u64 {
    r.detail.as_ref().unwrap()["mistakes"].as_u64().unwrap()
}

fn play(h: &mut Host) {
    h.click("Different in Taiwan");
    h.click("Words of a lesson");
    h.click("Start");
    h.wait(1300.0);
    h.key(" ");
    h.click("On one stroke");
    h.click("Back one stroke");
    h.focus("player-place");
    h.key("ArrowRight");
    h.click("Fast");
    h.click("Slow");
    h.click("Normal");
    h.click("Play");
    h.wait(700.0);
    let mut n = 0;
    while h.state() != "done" {
        h.wait(900.0);
        h.click("Trace it");
        if n == 1 {
            trace_one(h);
            wrong(h);
            h.wait(700.0);
            h.click("Watch again");
            h.wait(900.0);
            h.click("Trace it");
        }
        if n == 2 {
            wrong(h);
            h.wait(300.0);
            wrong(h);
            h.wait(1100.0);
        }
        trace_rest(h);
        h.wait(400.0);
        h.key("Enter");
        n += 1;
    }
    h.click("Practice only these 2");
    round(h, |_| {});
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn the_characters_that_differ_in_taiwan() {
    let mut h = Host::new();
    h.click("Different in Taiwan");
    h.click("Start");
    round(&mut h, |h| {
        h.wait(200.0);
        if quiz(h).glyph.c == "馬" {
            let second = stroke(h, 1);
            h.draw("pad", &second);
            h.wait(600.0);
        }
    });
    h.keep("play-taiwan");
}

#[test]
fn the_order_of_bi_ma_and_ji_matches_the_order_of_the_ministry_of_education() {
    let h = Host::new();
    let types = |g: &Glyph| -> String {
        let of = |i| match classify(g.median(i)) {
            StrokeKind::Horizontal | StrokeKind::Rising => '1',
            StrokeKind::Vertical => '2',
            StrokeKind::LeftFalling => '3',
            StrokeKind::Dot | StrokeKind::RightFalling => '4',
            StrokeKind::Hook | StrokeKind::Turn => '5',
        };
        (0..g.count()).map(of).collect()
    };
    for (c, official) in [("必", "45443"), ("馬", "2111254444"), ("及", "3554")] {
        let checked = &h.app().region.iter().find(|r| r.c == c).unwrap().checked;
        assert!(checked.contains(&format!("CNS11643 lists the stroke types {official}.")), "{c}: {checked}");
        assert!(checked.ends_with("The Ministry of Education shows the same order as CNS11643."), "{c}: {checked}");
        assert_eq!(types(&glyph(&h, c)), official, "{c}");
    }

    let start = |g: &Glyph, i: usize| g.median(i)[0];
    let bi = glyph(&h, "必");
    assert!((0..4).all(|i| bi.length(i) < bi.length(4)), "the long left-falling stroke comes last");
    assert!(start(&bi, 0)[0] < start(&bi, 2)[0] && start(&bi, 2)[0] < start(&bi, 3)[0], "left dot, top dot, right dot");
    let ma = glyph(&h, "馬");
    assert!(start(&ma, 0)[0] < start(&ma, 4)[0], "the first vertical is the left one");
    assert!(start(&ma, 1)[1] > start(&ma, 2)[1] && start(&ma, 2)[1] > start(&ma, 3)[1], "the second stroke is the top horizontal");
    let ji = glyph(&h, "及");
    assert!(start(&ji, 1)[1] > start(&ji, 2)[1], "the upper turn comes before the lower one");
}

#[test]
fn the_order_of_mainland_china_is_a_mistake() {
    let mut h = Host::new();
    h.click("Different in Taiwan");
    h.click("Start");
    let mut seen = vec![];
    round(&mut h, |h| {
        let c = quiz(h).glyph.c.clone();
        let (before, line, says) = match c.as_str() {
            "必" => (3, stroke(h, 4), "That is stroke 5. Write stroke 4 first."),
            "馬" => (0, stroke(h, 1), "That is stroke 2. Write stroke 1 first."),
            "及" => (1, [stroke(h, 1), stroke(h, 2)].concat(), "That is not stroke 2."),
            _ => return,
        };
        (0..before).for_each(|_| trace_one(h));
        assert_eq!((h.state(), quiz(h).mistakes()), ("tracing", 0), "{c}");
        h.draw("pad", &line);
        assert_eq!(h.state(), "stroke-wrong", "{c}");
        assert!(h.shows(says), "{c}: {}", h.text());
        seen.push(c);
    });
    assert_eq!(seen, ["及", "必", "馬"], "they are in the first round, those with few strokes first");
    assert_eq!(h.completes()[0]["mistakes"], 3);
}

#[test]
fn tracing_works_with_finger_mouse_and_stylus() {
    for (kind, pressure) in [(PointerKind::Touch, 0.0), (PointerKind::Mouse, 0.5), (PointerKind::Pen, 0.7)] {
        let mut h = Host::new();
        h.click("Start");
        h.click("Trace it");
        while h.state() != "complete" {
            assert_eq!(h.state(), "tracing", "{kind:?}");
            let line = stroke(&h, quiz(&h).next());
            h.draw_with("pad", &line, kind, pressure);
        }
        assert_eq!(h.state(), "complete", "{kind:?}");
        assert_eq!((h.last().correct, mistakes(h.last())), (Some(true), 0), "{kind:?}");
        h.key("Enter");
        h.click("Trace it");
        h.draw_with("pad", &[[20.0, 1000.0], [60.0, 1004.0], [110.0, 996.0]], kind, pressure);
        assert_eq!(h.state(), "stroke-wrong", "{kind:?}");
    }
}

#[test]
fn a_hand_that_rests_on_the_square_beside_the_stylus_is_not_a_stroke() {
    let mut h = Host::new();
    h.click("Start");
    h.click("Trace it");
    let line = stroke(&h, 0);
    h.draw_with("pad", &line, PointerKind::Pen, 0.6);
    h.draw_with("pad", &[[700.0, 900.0], [760.0, 910.0], [800.0, 930.0]], PointerKind::Touch, 0.0);
    assert_eq!((h.state(), quiz(&h).next(), quiz(&h).mistakes()), ("tracing", 1, 0));
}

#[test]
fn tracing_works_with_the_keyboard() {
    let mut h = Host::new();
    h.click("Start");
    h.key("Enter");
    assert_eq!(h.state(), "tracing");
    h.focus("pad");
    let pen = |h: &Host| -> Vec<f32> { h.attr("pad", "data-pen").unwrap().split(',').map(|n| n.parse().unwrap()).collect() };
    for p in &geom::resample(&stroke(&h, 0), 8) {
        for (axis, less, more) in [(0, "ArrowLeft", "ArrowRight"), (1, "ArrowUp", "ArrowDown")] {
            while (pen(&h)[axis] - p[axis]).abs() > 16.0 {
                let key = if pen(&h)[axis] > p[axis] { less } else { more };
                h.key(key);
            }
        }
        h.key(" ");
    }
    h.key("Enter");
    assert_eq!((h.state(), quiz(&h).next(), quiz(&h).mistakes()), ("tracing", 1, 0), "{}", h.said());
}

#[test]
fn completion_emits_applet_complete_with_a_mistake_count() {
    let mut h = Host::new();
    h.click("Start");
    let (mut made, mut n) = (0, 0);
    while h.state() != "done" {
        assert!(h.completes().is_empty(), "the round is not over yet");
        h.click("Trace it");
        for _ in 0..n % 3 {
            wrong(&mut h);
            made += 1;
        }
        trace_rest(&mut h);
        assert_eq!(mistakes(h.last()), n % 3);
        h.key("Enter");
        n += 1;
    }
    assert_eq!((n, made), (5, 4));
    assert_eq!(h.completes().len(), 1);
    assert_eq!(h.completes()[0]["mistakes"], 4);
    assert_eq!(h.completes()[0]["items"], 5);
    assert_eq!(h.results().iter().map(mistakes).sum::<u64>(), 4, "one result for each character, with its own mistakes");
    assert!(h.shows("3 to look at again"), "{}", h.text());

    h.key("Enter");
    round(&mut h, |_| {});
    assert_eq!(h.completes()[1]["mistakes"], 0);
    assert!(h.shows("All of them right"), "{}", h.text());
}

#[test]
fn the_other_characters_can_be_chosen_on_the_last_screen() {
    let mut h = Host::new();
    h.click("Start");
    round(&mut h, |_| {});
    h.click("Different in Taiwan");
    h.click("Practice again");
    assert_eq!(h.state(), "animating");
    let region: Vec<&String> = h.app().region.iter().map(|r| &r.c).collect();
    assert!(h.app().items.iter().all(|t| region.contains(&&t.c)));
    round(&mut h, |_| {});
    let modes: Vec<&Value> = h.completes().iter().map(|c| &c["mode"]).collect();
    assert_eq!(modes, ["words", "taiwan"]);
}

#[test]
fn the_strokes_are_written_one_after_another() {
    let mut h = Host::new();
    h.click("Start");
    let (g, mut done, mut seen) = (player(&h).glyph.clone(), 0, BTreeSet::new());
    assert_eq!((h.state(), strokes_in(&h, Ink::Line), strokes_in(&h, Ink::Fg)), ("animating", g.count(), 0));
    while player(&h).playing {
        h.wait(50.0);
        let now = player(&h).done();
        assert!(now == done || now == done + 1, "{done}, then {now}");
        done = now;
        assert_eq!(strokes_in(&h, Ink::Fg), done, "the finished strokes are black");
        let blue = drawn(&h).iter().filter(|d| matches!(d, Draw::Reveal { ink: Ink::Accent, part, .. } if *part > 0.0)).count();
        assert!(blue < 2, "only the stroke that is being written is blue");
        if blue == 1 {
            seen.insert(done);
        }
    }
    assert_eq!((done, seen), (g.count(), (0..g.count()).collect()));
    assert_eq!(h.state(), "animating", "the learner decides when to trace");
    h.click("Trace it");
    assert_eq!(h.state(), "tracing");
}

#[test]
fn the_learner_goes_through_the_strokes_alone() {
    let mut h = Host::new();
    h.click("Start");
    h.key(" ");
    let at = |h: &Host| (player(h).playing, player(h).place());
    assert_eq!(at(&h), (false, 0.0), "the space bar stops the brush");
    h.click("On one stroke");
    h.click("On one stroke");
    assert_eq!(at(&h), (false, 2.0));
    assert_eq!(strokes_in(&h, Ink::Fg), 2);
    h.click("Back one stroke");
    assert_eq!(at(&h), (false, 1.0));
    h.focus("player-place");
    h.key("ArrowRight");
    assert_eq!(at(&h), (false, 2.0));
}

#[test]
fn the_speed_changes_how_long_the_strokes_take_and_is_kept() {
    let mut h = Host::new();
    h.click("Start");
    h.key(" ");
    let took = |h: &mut Host, speed: &str| {
        h.click(speed);
        h.click("Play");
        let from = h.now;
        while player(h).playing {
            h.wait(20.0);
        }
        h.now - from
    };
    h.click("Play");
    h.wait(6000.0);
    let (slow, normal, fast) = (took(&mut h, "Slow"), took(&mut h, "Normal"), took(&mut h, "Fast"));
    assert!((slow / normal - 2.0).abs() < 0.1 && (normal / fast - 2.0).abs() < 0.1, "{slow}, {normal}, {fast}");
    h.reload();
    assert_eq!(h.app().speed, Speed::Fast);
    assert_eq!(player(&h).speed, 2.0);
}

#[test]
fn nothing_starts_by_itself_for_a_learner_who_asked_for_less_motion() {
    let mut h = Host::new();
    h.engine.still = true;
    h.click("Start");
    h.wait(2000.0);
    assert_eq!((h.state(), player(&h).playing, player(&h).place()), ("animating", false, 0.0));
    assert!(h.shows("Press Play to watch"), "{}", h.text());
    h.click("Play");
    h.wait(300.0);
    assert!(player(&h).place() > 0.0);
    assert!(!h.shows("Press Play"));
}

#[test]
fn a_wrong_stroke_is_explained_and_the_right_one_is_shown() {
    let mut h = Host::new();
    h.click("Start");
    h.click("Trace it");
    trace_one(&mut h);
    wrong(&mut h);
    assert_eq!(h.state(), "stroke-wrong");
    assert!(h.shows("That is not stroke 2. Check its place, length and shape."), "{}", h.text());
    h.wait(300.0);
    let shown = |h: &Host| drawn(h).iter().any(|d| matches!(d, Draw::Reveal { ink: Ink::Accent, .. }));
    assert!(shown(&h), "the right stroke is written over the model");
    h.wait(900.0);
    assert!(!shown(&h));
    assert_eq!(h.state(), "stroke-wrong", "the reason stays until the stroke is right");
    trace_one(&mut h);
    assert_eq!(h.state(), "tracing");
    assert!(!h.shows("That is not"), "{}", h.text());
}

#[test]
fn watching_again_keeps_the_traced_strokes() {
    let mut h = Host::new();
    h.click("Start");
    h.click("Trace it");
    trace_one(&mut h);
    trace_one(&mut h);
    wrong(&mut h);
    let before = quiz(&h).written();
    h.key("w");
    assert_eq!((h.state(), player(&h).playing), ("animating", true));
    h.wait(1500.0);
    h.click("Trace it");
    assert_eq!((h.state(), quiz(&h).next()), ("tracing", 2));
    assert_eq!(quiz(&h).written(), before);
}

#[test]
fn the_finished_character_shows_which_strokes_went_wrong() {
    let mut h = one("我");
    h.click("Trace it");
    trace_one(&mut h);
    wrong(&mut h);
    wrong(&mut h);
    trace_one(&mut h);
    wrong(&mut h);
    trace_rest(&mut h);
    h.wait(600.0);
    let n = quiz(&h).glyph.count();
    assert!(h.shows("3 mistakes, in strokes 2 and 3"), "{}", h.text());
    assert_eq!((strokes_in(&h, Ink::Accent), strokes_in(&h, Ink::Fg)), (2, n - 2));
    assert_eq!(drawn(&h).iter().filter(|d| matches!(d, Draw::Text { .. })).count(), n, "every stroke has its number");
}

#[test]
fn a_result_is_a_trace_of_one_character() {
    let mut h = Host::new();
    h.click("Start");
    round(&mut h, |h| {
        if h.app().run.at() == 1 {
            wrong(h);
        }
    });
    let items = h.app().items.clone();
    assert_eq!(h.results().len(), items.len());
    for (i, (r, t)) in h.results().iter().zip(&items).enumerate() {
        assert_eq!((r.skill(), r.note("word")), (Some(Skill::Trace), Some(t.c.as_str())));
        assert_eq!(r.note("in"), Some(t.word.as_str()).filter(|w| *w != t.c));
        assert_eq!((r.correct, r.hints_used), (Some(i != 1), Some(u32::from(i == 1))), "{}", t.c);
        assert_eq!(r.error_type, (i == 1).then_some(ErrorType::Shape));
    }
}

#[test]
fn each_of_the_13_characters_says_what_is_particular_in_taiwan() {
    let mut h = Host::new();
    h.click("Different in Taiwan");
    let mut seen = BTreeSet::new();
    for _ in 0..3 {
        h.click_id(if h.state() == "idle" { "go" } else { "again" });
        while h.state() != "done" {
            h.click("Trace it");
            trace_rest(&mut h);
            let c = quiz(&h).glyph.c.clone();
            let note = h.app().region.iter().find(|r| r.c == c).unwrap().taiwan.clone();
            assert!(h.shows(&format!("In Taiwan: {note}")), "{c}: {}", h.text());
            seen.insert(c);
            h.key("Enter");
        }
    }
    assert_eq!(seen, h.app().region.iter().map(|r| r.c.clone()).collect());
    assert_eq!(seen.len(), 13);
}

#[test]
fn a_round_has_5_characters_and_those_with_few_strokes_come_first() {
    for deck in ["Words of a lesson", "Different in Taiwan"] {
        let mut h = Host::new();
        h.click(deck);
        h.click("Start");
        let mut n = vec![];
        round(&mut h, |h| n.push(quiz(h).glyph.count()));
        assert!(n.len() == 5 && n.is_sorted(), "{deck}: {n:?}");
    }
}

#[test]
fn each_character_stands_with_its_reading_and_its_meaning() {
    let mut h = Host::with(json!({ "options": { "lesson": 0 } }));
    let chars = h.env().pack::<ts_kit::packs::WritingPack>("writing").unwrap().chars;
    h.click("Start");
    while h.state() != "done" {
        let t = h.app().item().clone();
        let (own, word) = (chars.iter().find(|e| e.w == t.c), h.env().word(&t.word).unwrap().clone());
        let around = format!("in {}, {}", word.w, word.en);
        let here = word.py.split(' ').nth(t.place).unwrap().to_string();
        let en = if t.word == t.c { word.en } else { own.filter(|e| e.py == here).map_or_else(String::new, |e| e.en.clone()) };
        for screen in ["animating", "tracing", "complete"] {
            assert_eq!(h.state(), screen);
            assert!(h.shows(&en), "{}: {}", t.c, h.text());
            assert_eq!(reading(&h), here, "{}", t.c);
            assert_eq!(h.shows(&around), t.word != t.c, "{}: {}", t.c, h.text());
            match screen {
                "animating" => h.click("Trace it"),
                "tracing" => trace_rest(&mut h),
                _ => h.key("Enter"),
            }
        }
    }
}

#[test]
fn characters_with_mistakes_come_back() {
    let mut h = Host::new();
    h.click("Start");
    let mut hard = String::new();
    round(&mut h, |h| {
        if h.app().run.at() == 2 {
            hard = h.app().item().c.clone();
            wrong(h);
        }
    });
    assert!(h.app().next.iter().any(|t| t.c == hard), "it is in the next round");
    h.click("Practice only this one");
    assert_eq!(h.app().items.iter().map(|t| t.c.clone()).collect::<Vec<_>>(), [hard]);
}

#[test]
fn a_reload_keeps_the_screen_and_the_strokes() {
    let mut h = Host::new();
    h.click("Different in Taiwan");
    h.click("Start");
    let same = |h: &mut Host| {
        let of = |h: &Host| (h.state(), h.text(), h.app().items.clone(), quiz(h).written());
        let before = of(h);
        h.reload();
        assert_eq!(of(h), before);
    };
    same(&mut h);
    h.click("Trace it");
    trace_one(&mut h);
    same(&mut h);
    wrong(&mut h);
    assert_eq!(h.state(), "stroke-wrong");
    same(&mut h);
    trace_rest(&mut h);
    h.wait(300.0);
    same(&mut h);
    h.key("Enter");
    same(&mut h);
    round(&mut h, |_| {});
    let end = h.text();
    h.reload();
    assert_eq!((h.state(), h.text()), ("done", end));
}

#[test]
fn a_character_outside_the_practice_set_is_fetched() {
    let mut h = Host::with(json!({ "vocab": { "version": 1, "source": "student", "items": [
        { "id": "1", "hanzi": "烏龜", "zhuyin": "ㄨ ㄍㄨㄟ", "gloss": "turtle" }
    ]}}));
    h.click("Start");
    assert!(h.shows("in 烏龜, turtle"), "{}", h.text());
    h.click("Trace it");
    trace_one(&mut h);
    trace_one(&mut h);
    h.reload();
    assert_eq!((h.state(), quiz(&h).next()), ("tracing", 2), "the strokes are kept although the character is fetched again");
    trace_rest(&mut h);
    h.key("Enter");
    round(&mut h, |_| {});
    assert_eq!(h.results().len(), 2);
}

fn one(c: &str) -> Host {
    let mut h =
        Host::with(json!({ "vocab": { "version": 1, "source": "student", "items": [{ "id": "one", "hanzi": c, "gloss": "one" }] } }));
    h.click("Start");
    assert_eq!(h.app().item().c, c);
    h
}
fn alone(h: &Host) -> Option<usize> {
    h.app().alone()
}
fn trace_alone(h: &mut Host) {
    let k = alone(h);
    while alone(h) == k {
        trace_one(h);
    }
}

#[test]
fn every_component_is_traced_by_itself_before_the_character_is_put_together() {
    let mut h = one("語");
    assert_eq!(player(&h).glyph.count(), 14, "first the whole character is written");
    h.click("Trace it");
    assert_eq!((alone(&h), quiz(&h).glyph.count()), (Some(0), 7));
    assert!(h.shows("Component 1 of 語") && h.shows("Stroke 1 of 7. Start at the dot"), "{}", h.text());
    trace_alone(&mut h);
    assert_eq!((h.state(), alone(&h), quiz(&h).glyph.count(), quiz(&h).next()), ("tracing", Some(1), 7, 0));
    assert!(h.said().contains("Now component 2"), "{}", h.said());
    trace_alone(&mut h);
    assert_eq!((h.state(), alone(&h), quiz(&h).glyph.count(), quiz(&h).next()), ("tracing", None, 14, 0));
    assert!(h.shows("Put 語 together") && h.shows("Component 1: stroke 1 of 7."), "{}", h.text());
    assert!(h.results().is_empty());
    for _ in 0..7 {
        trace_one(&mut h);
    }
    assert!(h.shows("Component 2: stroke 1 of 7."), "{}", h.text());
    trace_rest(&mut h);
    assert!(h.shows("No mistakes"), "{}", h.text());
    assert_eq!((h.results().len(), h.last().correct), (1, Some(true)));
    let parts = &h.last().detail.as_ref().unwrap()["components"];
    assert_eq!(parts[0], json!({ "c": "言", "strokes": 7, "mistakes": 0 }));
}

#[test]
fn the_component_flies_to_its_place_and_never_holds_up_the_pen() {
    let mut h = one("語");
    h.click("Trace it");
    trace_alone(&mut h);
    let all = drawn(&h).len();
    h.wait(300.0);
    assert_eq!((strokes_in(&h, Ink::Line), strokes_in(&h, Ink::Accent)), (14, 7));
    h.wait(700.0);
    assert_ne!(drawn(&h).len(), all, "the next component is there");
    let mut h = one("語");
    h.click("Trace it");
    trace_alone(&mut h);
    trace_one(&mut h);
    assert_eq!((h.state(), alone(&h), quiz(&h).next()), ("tracing", Some(1), 1));
}

#[test]
fn a_box_is_started_filled_and_closed() {
    let mut h = one("國");
    h.click("Trace it");
    trace_alone(&mut h);
    trace_alone(&mut h);
    assert!(h.shows("Start the box: stroke 1 of 3."), "{}", h.text());
    let inside = stroke(&h, 2);
    h.draw("pad", &inside);
    assert!(h.shows("That is the inside. Start the box first."), "{}", h.text());
    trace_one(&mut h);
    trace_one(&mut h);
    assert!(h.shows("Write the inside: stroke 1 of 8."), "{}", h.text());
    let close = stroke(&h, 10);
    h.draw("pad", &close);
    assert!(h.shows("That closes the box. Write the inside first."), "{}", h.text());
    while quiz(&h).next() < 10 {
        trace_one(&mut h);
    }
    assert!(h.shows("Close the box: stroke 3 of 3."), "{}", h.text());
    trace_one(&mut h);
    assert!(h.shows("2 mistakes, in components 1 and 2"), "{}", h.text());
}

#[test]
fn a_component_that_is_known_is_not_traced_alone_again() {
    let mut h = one("語");
    h.click("Trace it");
    trace_rest(&mut h);
    assert!(h.app().known.contains("言7") && h.app().known.contains("吾7"));
    h.key("Enter");
    h.click("Practice again");
    h.click("Trace it");
    assert_eq!((alone(&h), quiz(&h).glyph.count()), (None, 14));
    assert!(h.shows("You know these components. Now put them together."), "{}", h.text());
    wrong(&mut h);
    wrong(&mut h);
    trace_rest(&mut h);
    assert!(h.shows("2 mistakes, in component 1"), "{}", h.text());
    assert!(!h.app().known.contains("言7") && h.app().known.contains("吾7"), "two mistakes bring the component back");
}

#[test]
fn a_component_that_stands_twice_is_traced_alone_once() {
    let mut h = one("多");
    h.click("Trace it");
    trace_alone(&mut h);
    assert_eq!((alone(&h), quiz(&h).glyph.count()), (None, 6));
}

#[test]
fn a_reload_keeps_the_component() {
    let mut h = one("語");
    h.click("Trace it");
    wrong(&mut h);
    trace_alone(&mut h);
    trace_one(&mut h);
    let saved = h.saved();
    h.reload();
    assert_eq!((h.state(), alone(&h), quiz(&h).next()), ("tracing", Some(1), 1));
    assert_eq!(h.saved(), saved);
    trace_rest(&mut h);
    assert!(h.shows("1 mistake, in component 1"), "{}", h.text());
    assert_eq!((mistakes(h.last()), h.last().correct, h.last().error_type), (1, Some(false), Some(ErrorType::Shape)));
}

fn learning(words: Value) -> Host {
    Host::with(json!({ "seed": 3, "options": { "learning": words } }))
}

#[test]
fn my_words_are_the_ones_the_student_marked_and_only_then() {
    let mine = json!([
        { "id": "銀行", "hanzi": "銀行", "zhuyin": "ㄧㄣˊ ㄏㄤˊ", "gloss": "bank" },
        { "id": "行", "hanzi": "行", "gloss": "OK" },
    ]);
    let mut h = learning(mine);
    assert!(h.shows("My words") && h.shows("Words of a lesson") && h.shows("that you marked as learning"), "{}", h.text());
    assert_eq!(h.app().deck, Deck::Mine);
    let next: BTreeSet<String> = h.app().next.iter().map(|t| t.c.clone()).collect();
    assert_eq!(next, ["銀", "行"].map(String::from).into());
    h.click("Words of a lesson");
    assert!(h.shows("The characters of this lesson’s words."));
    h.reload();
    assert_eq!(h.app().deck, Deck::Words, "the choice is kept");

    let none = learning(json!([]));
    assert!(!none.shows("My words") && none.shows("Words of a lesson"), "{}", none.text());
    assert_eq!(none.app().deck, Deck::Words);
}

#[test]
fn a_deck_that_was_never_chosen_makes_room_for_my_words() {
    let mut h = Host::new();
    h.click("Start");
    round(&mut h, |_| {});
    assert!(h.app().save()["deck"].is_null());
    h.click("Words of a lesson");
    assert_eq!(h.app().save()["deck"], json!("words"));
}

#[test]
fn a_character_is_read_as_in_its_word() {
    let mut h = learning(json!([{ "id": "銀行", "hanzi": "銀行", "zhuyin": "ㄧㄣˊ ㄏㄤˊ", "gloss": "bank" }]));
    h.click("Start");
    trace_until(&mut h, "行");
    assert_eq!(reading(&h), "háng");
    assert!(h.shows("in 銀行, bank"), "{}", h.text());
}

fn trace_until(h: &mut Host, c: &str) {
    while h.app().item().c != c {
        h.click("Trace it");
        trace_rest(h);
        h.key("Enter");
    }
}

#[test]
fn a_light_syllable_in_its_word_is_not_shown_with_a_full_tone() {
    let mut h = learning(json!([{ "id": "桌子", "hanzi": "桌子", "zhuyin": "ㄓㄨㄛ ˙ㄗ", "gloss": "table" }]));
    h.click("Start");
    trace_until(&mut h, "子");
    assert_eq!(reading(&h), "zi");
    assert!(h.shows("in 桌子, table") && !h.shows("child"), "{}", h.text());
}

#[test]
fn a_marked_word_that_came_without_sound_or_meaning_gets_them_from_the_exercises() {
    let mut h = learning(json!([{ "id": "鼻子", "hanzi": "鼻子", "gloss": "" }]));
    h.click("Start");
    trace_until(&mut h, "子");
    assert_eq!(reading(&h), "zi");
    assert!(h.shows("in 鼻子, nose"), "{}", h.text());
}

#[test]
fn a_marked_word_nobody_knows_has_no_sound_and_no_loose_comma() {
    let mut h = learning(json!([{ "id": "塌鼻子", "hanzi": "塌鼻子", "gloss": "" }]));
    h.click("Start");
    trace_until(&mut h, "子");
    assert!(!all(&h.view()).iter().any(|(_, e)| e.class == "cellbox pin"), "no sound");
    assert!(h.shows("in 塌鼻子") && !h.shows("塌鼻子,") && !h.shows("child"), "{}", h.text());
}

#[test]
fn a_missed_character_of_a_marked_word_is_in_the_review() {
    let mut h = learning(json!([{ "id": "瓷器", "hanzi": "瓷器", "zhuyin": "ㄘˊ ㄑㄧˋ", "gloss": "porcelain" }]));
    h.click("Start");
    round(&mut h, |h| {
        if h.app().item().c == "瓷" {
            wrong(h);
        }
    });
    assert!(h.shows("1 to look at again") && h.shows("porcelain") && h.shows("1 mistake"), "{}", h.text());
}

#[test]
fn a_list_without_stroke_data_leaves_the_13_characters() {
    let mut h = Host::with(json!({ "vocab": { "version": 1, "source": "student", "items": [
        { "id": "1", "hanzi": "龘", "zhuyin": "ㄉㄚˊ", "gloss": "the look of a flying dragon" }
    ]}}));
    assert!(!h.controls().iter().any(|c| c == "My words" || c == "Your own words"), "{:?}", h.controls());
    assert!(h.shows("13 characters whose strokes are taught differently in mainland China."), "{}", h.text());
    h.click("Start");
    assert_eq!(h.app().items[0].c, "及");
}

#[test]
fn the_first_screen_links_to_the_ministry_of_education() {
    let h = Host::new();
    let view = h.view();
    let list = all(&view);
    let link = list.iter().find(|(_, e)| e.tag == "a").expect("no link").1;
    assert_eq!(link.get("href"), Some("https://stroke-order.learningweb.moe.edu.tw/"));
    assert!(h.controls().iter().any(|c| c == "Ministry of Education"));
}

#[test]
fn a_round_that_waited_in_another_lesson_has_the_newest_components_and_speed() {
    let lesson = |n: u8| json!({ "options": { "lesson": n, "stay": true } });
    let mut h = Host::with(lesson(5));
    h.click("Start");
    h.click("Trace it");
    trace_one(&mut h);
    let (waits, learnt) = (h.app().run.ids.clone(), h.app().known.len());
    h.open(lesson(6));
    h.click("Start");
    h.click("Fast");
    h.click("Trace it");
    trace_rest(&mut h);
    let known = h.app().known.clone();
    assert!(known.len() > learnt);
    h.open(lesson(5));
    assert_eq!((h.state(), &h.app().run.ids, quiz(&h).next()), ("tracing", &waits, 1));
    assert_eq!((h.app().speed, &h.app().known), (Speed::Fast, &known));
}
