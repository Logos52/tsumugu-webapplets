use a006_mastery_ladder::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;
use ts_kit::sched::ladder::Rung;

type Host = TestHost<App>;

/// Goes through the example: opens ladders, tries every kind of result on a word, and uses
/// the rungs as a filter. In the end the learner's own ladders are on the screen.
fn play(h: &mut Host) {
    tap(h, "See an example");
    h.wait(700.0);
    h.click_id("ov-3");
    h.wait(300.0);
    tap(h, "Show all words");
    tap(h, "Says the tone");
    tap(h, "Writes it by hand");
    h.click_id(&card(h, 4));
    h.wait(700.0);
    for b in [
        "Picked it among several",
        "Remembered it",
        "Used it in a sentence",
        "Said the right tone",
        "Wrote it from memory",
        "Could not remember it",
    ] {
        tap(h, b);
        h.wait(400.0);
    }
    h.key("Escape");
    h.wait(500.0);
    tap(h, "Show 24 more");
    tap(h, "Leave the example");
    h.key("Enter");
    h.wait(300.0);
    h.click_id("ov-0");
    h.wait(300.0);
    h.click_id("ov-0");
    h.wait(300.0);
    h.click_id(&card(h, 0));
    tap(h, "All words");
}

/// Presses a control and waits a moment, so that the screen is at rest before the next press.
fn tap(h: &mut Host, name: &str) {
    h.click(name);
    h.wait(120.0);
}

/// The id of the ladder at a place on the wall.
fn card(h: &Host, n: usize) -> String {
    format!("w-{}", h.app().listed(&h.env())[n].0)
}

/// Another applet logs a result for a word.
fn log(h: &mut Host, w: &str, s: Skill, right: bool) {
    h.now += 1000.0;
    h.other_result("other-applet", Scored::new(w).right(right).word(w).skill(s));
}
fn step(h: &Host, w: &str) -> usize {
    h.app().own.step(w)
}
fn open(h: &mut Host, w: &str) {
    if h.state() == "word-detail" {
        h.key("Escape");
    }
    let i = h.env().words.iter().position(|x| x.w == w).unwrap();
    h.click_id(&format!("w-{i}"));
}

/// The open word stands on this rung.
fn here(h: &Host, rung: &str) -> bool {
    let t = h.text_in("ladder").replace('\n', " ");
    t.contains(&format!("{rung}The word is here now")) || t.contains(&format!("{rung} The word is here now"))
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn the_rungs_are_seen_recognised_recalled_and_produced() {
    let mut h = Host::new();
    h.click("Open the ladders");
    assert_eq!(h.state(), "ladder-view");
    let names: Vec<String> = (1..5).map(|r| h.text_in(&format!("ov-{r}"))).collect();
    for (n, want) in names.iter().zip(["Seen", "Recognised", "Recalled", "Produced in a sentence"]) {
        assert!(n.contains(want), "{n}");
    }
    log(&mut h, "桌子", Skill::Recognise, true);
    open(&mut h, "桌子");
    let t = h.text_in("ladder");
    let at: Vec<Option<usize>> = ["Produced in a sentence", "Recalled", "Recognised", "Seen"].iter().map(|r| t.find(r)).collect();
    assert!(at.iter().all(Option::is_some) && at.is_sorted(), "the highest rung is at the top: {t}");
    assert!(here(&h, "Recognised"));
}

#[test]
fn tone_and_handwriting_are_rungs_that_can_be_added() {
    let mut h = Host::new();
    log(&mut h, "桌子", Skill::Tone, true);
    open(&mut h, "桌子");
    assert!(!h.text().contains("Says the tone") && !h.text().contains("by hand"), "both are off at first");
    assert!(!h.text().contains("Tone rung"));
    h.key("Escape");
    h.click("Says the tone");
    h.click("Writes it by hand");
    let of = |h: &Host| h.controls().into_iter().find(|c| c.starts_with("桌子, ")).unwrap();
    assert!(of(&h).ends_with("tone: yes. by hand: not yet."), "{}", of(&h));
    open(&mut h, "桌子");
    assert!(h.shows("Says the tone") && h.shows("Reached ✓") && h.shows("Not yet") && h.shows("Tone rung reached"));
    // Neither of them moves the word itself.
    assert_eq!(step(&h, "桌子"), 1);
    h.reload();
    assert!(h.app().sides.tone && h.app().sides.hand, "the choice is kept");
}

#[test]
fn a_word_is_written_by_hand_when_each_character_is() {
    let mut h = Host::new();
    log(&mut h, "桌", Skill::Write, true);
    assert!(!h.app().own.by_hand("桌子"));
    log(&mut h, "子", Skill::Copy, true);
    assert!(!h.app().own.by_hand("桌子"), "copying is not writing from memory");
    log(&mut h, "子", Skill::Write, true);
    assert!(h.app().own.by_hand("桌子"));
    assert!(!h.app().own.by_hand("椅子"));
    log(&mut h, "子", Skill::Write, false);
    assert!(!h.app().own.by_hand("桌子"));
    // The character was met inside this word.
    h.other_result("write-from-memory", Scored::new("x").right(true).word("桌").skill(Skill::Write).with("in", "桌子"));
    assert_eq!(step(&h, "桌子"), 1);
}

/// Every kind of result at every rung, right and wrong, with and without a hint.
#[test]
fn a_word_moves_up_only_by_the_rule_of_the_rung() {
    use Skill::*;
    let all = [Recognise, Recall, Produce, Tone, Listen, Trace, Copy, Write, Component, Grammar, Read, Speak, Type, Plan];
    let way = [Recognise, Recall, Produce];
    for from in 1..5 {
        for skill in all {
            for right in [true, false] {
                for hints in [0, 1] {
                    let mut h = Host::new();
                    h.other_result("other-applet", Scored::new("a").word("桌子"));
                    for s in way.iter().take(from - 1) {
                        log(&mut h, "桌子", *s, true);
                    }
                    assert_eq!(step(&h, "桌子"), from);
                    let r = Scored::new("a").right(right).word("桌子").skill(skill).hints(hints);
                    h.now += 1000.0;
                    h.other_result("other-applet", r);
                    // The rung this kind of answer belongs to.
                    let rung = match skill {
                        Recognise | Listen => 2,
                        Recall | Type => 3,
                        Produce => 4,
                        _ => 0,
                    };
                    let up = right && hints == 0 && rung > from;
                    let down = !right && rung > 0 && rung <= from;
                    let want = if up { from + 1 } else { from - usize::from(down) };
                    assert_eq!(step(&h, "桌子"), want, "{skill:?} {right} {hints} from {from}");
                }
            }
        }
    }
}

#[test]
fn a_failed_recall_moves_down_one_rung_at_most() {
    for (from, want) in [(1, 1), (2, 2), (3, 2), (4, 3)] {
        let mut h = Host::new();
        log(&mut h, "桌子", Skill::Recognise, false);
        for s in [Skill::Recognise, Skill::Recall, Skill::Produce].iter().take(from - 1) {
            log(&mut h, "桌子", *s, true);
        }
        assert_eq!(step(&h, "桌子"), from);
        log(&mut h, "桌子", Skill::Recall, false);
        assert_eq!(step(&h, "桌子"), want, "from {from}");
    }
}

#[test]
fn the_ladder_survives_a_reload_and_is_in_the_export() {
    let mut h = Host::new();
    for s in [Skill::Recognise, Skill::Recall, Skill::Tone] {
        log(&mut h, "桌子", s, true);
    }
    h.click("Says the tone");
    open(&mut h, "桌子");
    let (books, text) = (h.app().own.clone(), h.text());
    h.reload();
    assert_eq!(h.app().own, books);
    assert_eq!((h.state(), h.text()), ("word-detail", text));
    let file: Value = serde_json::from_str(&h.export()).unwrap();
    let saved = &file["data"]["mastery-ladder"]["kept"]["words"]["桌子"]["ladder"];
    assert_eq!(*saved, json!({ "rung": "recalled", "tone": true, "writing": false }));
    let mut other = Host::new();
    other.import(&h.export());
    assert_eq!(other.app().own, books);
}

/// The log keeps only the newest results. The word stays where it was.
#[test]
fn a_word_keeps_its_rung_when_old_results_leave_the_log() {
    let mut h = Host::new();
    log(&mut h, "桌子", Skill::Recognise, true);
    log(&mut h, "桌子", Skill::Recall, true);
    log(&mut h, "桌", Skill::Write, true);
    let (before, kept) = (h.app().own.clone(), h.app().own.keep());
    h.now += 1000.0;
    let newer = AppletResult {
        applet: "other-applet".into(),
        learner_id: "guest".into(),
        item_id: "a".into(),
        at: ts_core::time::iso(h.now),
        correct: Some(true),
        error_type: None,
        hints_used: None,
        confidence: None,
        duration_ms: None,
        detail: json!({ "word": "桌子", "skill": "produce" }).as_object().cloned(),
    };
    let after = Books::read(std::slice::from_ref(&newer), &kept);
    assert_eq!(after.ladder("桌子").rung, Rung::Produced);
    assert_eq!(after.words["桌子"].moves.len(), 3);
    assert_eq!(after.hand, before.hand);
    assert_eq!(Books::read(&[], &kept), before);
}

#[test]
fn every_word_has_a_ladder() {
    let mut h = Host::new();
    log(&mut h, "桌子", Skill::Recognise, true);
    while h.has_id("more") {
        h.click_id("more");
    }
    let names = h.controls();
    for w in &h.env().words {
        assert!(names.iter().any(|n| n.starts_with(&format!("{}, {}. ", w.w, w.en))), "{}", w.w);
    }
}

#[test]
fn opening_a_word_shows_the_results_that_moved_it() {
    let mut h = Host::new();
    log(&mut h, "桌子", Skill::Recognise, false);
    log(&mut h, "桌子", Skill::Recognise, true);
    log(&mut h, "桌子", Skill::Recognise, true);
    log(&mut h, "桌子", Skill::Type, true);
    log(&mut h, "桌子", Skill::Recall, false);
    open(&mut h, "桌子");
    let t = h.text();
    let part = t.split("Results that moved it").nth(1).unwrap();
    let want = ["Down to recognised", "Up to recalled", "Up to recognised", "Met for the first time"];
    let at: Vec<usize> = want.iter().map(|w| part.find(w).unwrap_or_else(|| panic!("{w} is missing: {part}"))).collect();
    assert!(at.is_sorted(), "the newest comes first");
    assert_eq!(part.matches("17 Dec").count(), 4, "the third result moved nothing: {part}");
    assert!(part.contains("Other applet"));
}

#[test]
fn without_results_it_says_what_to_do() {
    let mut h = Host::new();
    assert_eq!(h.state(), "idle");
    assert!(h.shows("There are no results yet") && h.shows("answer questions about it in another applet"));
    h.click("Open the ladders");
    assert!(h.shows("No results yet. Answer questions"));
    log(&mut h, "桌子", Skill::Recognise, true);
    assert!(!h.shows("No results yet"));
}

#[test]
fn a_result_moves_the_word_at_once() {
    let mut h = Host::new();
    let i = h.env().words.iter().position(|w| w.w == "桌子").unwrap();
    log(&mut h, "桌子", Skill::Recognise, true);
    assert_eq!(h.state(), "ladder-view", "the first result opens the ladders");
    assert_eq!(h.app().listed(&h.env())[0].0, i, "the word that moved comes first");
    log(&mut h, "椅子", Skill::Recognise, true);
    log(&mut h, "桌子", Skill::Recall, true);
    assert!(matches!(h.fx.last(), Some(Fx::Float { at, text, .. }) if *at == format!("w-{i}") && text == "Up to recalled"));
    assert_eq!(h.said(), "table; desk: up to recalled");
    open(&mut h, "桌子");
    log(&mut h, "桌子", Skill::Recall, false);
    assert!(matches!(h.fx.last(), Some(Fx::Float { at, .. }) if at == "ladder"));
    assert!(here(&h, "Recognised"));
}

#[test]
fn the_example_is_not_taken_for_results() {
    let mut h = Host::new();
    h.click("See an example");
    assert!(h.shows("not your results"));
    h.click_id(&card(&h, 0));
    h.click("Remembered it");
    assert!(h.results().is_empty() && h.store().log().is_empty() && h.app().own.words.is_empty());
    h.reload();
    assert!(h.shows("not your results"));
    log(&mut h, "桌子", Skill::Recognise, true);
    assert!(h.app().example.is_none(), "the first own result takes the place of the example");
}

#[test]
fn the_arrow_keys_go_from_ladder_to_ladder() {
    let mut h = Host::new();
    h.click("Open the ladders");
    let (a, b) = (card(&h, 0), card(&h, 1));
    h.focus(&a);
    h.key("ArrowRight");
    assert_eq!(h.focused(), Some(b.as_str()));
    h.key("ArrowLeft");
    h.key("Enter");
    assert_eq!(h.state(), "word-detail");
    h.key("Escape");
    assert_eq!(h.focused(), Some(a.as_str()), "the focus goes back to the word");
}
