use a114_writing_progress_map::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::packs::WritingPack;
use ts_kit::prelude::*;

type Host = TestHost<App>;

/// Goes through the example and then opens the learner's own map.
fn play(h: &mut Host) {
    tap(h, "See an example");
    h.wait(700.0);
    h.click_id("c-0-1");
    h.wait(700.0);
    for b in ["Forgot a stroke", "Traced it", "Copied it", "Wrote it from memory"] {
        tap(h, b);
        h.wait(500.0);
    }
    h.wait(1200.0);
    h.key("Escape");
    h.wait(400.0);
    h.key("ArrowRight");
    h.key("Enter");
    h.wait(500.0);
    tap(h, "All characters");
    tap(h, "Started (6)");
    tap(h, "Finished (3)");
    tap(h, "All (261)");
    h.click_id("more-0");
    h.wait(300.0);
    tap(h, "Leave the example");
    h.key("Enter");
    h.wait(300.0);
    h.click_id("c-0-3");
    h.wait(300.0);
    tap(h, "All characters");
}

/// Presses a control and waits a moment, so that the screen is at rest before the next press.
fn tap(h: &mut Host, name: &str) {
    h.click(name);
    h.wait(120.0);
}

fn log(h: &mut Host, r: Scored) {
    h.now += 1000.0;
    h.other_result("other-applet", r);
}
fn wrote(h: &mut Host, c: &str, s: Skill, right: bool) {
    log(h, Scored::new(c).right(right).word(c).skill(s));
}
fn name(h: &Host, c: &str) -> String {
    let id = h.app().id(c).unwrap_or_else(|| panic!("{c} is not on the wall"));
    h.attr(&id, "aria-label").unwrap()
}
fn open(h: &mut Host, c: &str) {
    let id = h.app().id(c).unwrap();
    h.click_id(&id);
}

/// A list in which two lessons appear.
fn lessons() -> Value {
    let item = |id: &str, w: &str, zy: &str, en: &str, b: u8, l: u8| json!({ "id": id, "hanzi": w, "zhuyin": zy, "gloss": en, "lesson": { "book": b, "lesson": l } });
    json!({ "vocab": { "version": 1, "source": "student", "items": [
        item("1", "買", "ㄇㄞˇ", "to buy", 1, 4),
        item("2", "茶", "ㄔㄚˊ", "tea", 1, 4),
        item("3", "咖啡", "ㄎㄚ ㄈㄟ", "coffee", 1, 4),
        item("4", "桌子", "ㄓㄨㄛ ˙ㄗ", "table", 2, 1),
        { "id": "5", "hanzi": "貓", "zhuyin": "ㄇㄠ", "gloss": "cat" },
    ]}})
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

/// Every character of the practice set, through all three steps.
#[test]
fn each_character_shows_trace_copy_and_memory_from_results() {
    let mut h = Host::new();
    h.strict = false;
    let pack: WritingPack = h.env().pack("writing").unwrap();
    assert!(pack.chars.len() > 250);
    h.click("Open the map");
    while let Some(id) = ["more-0"].into_iter().find(|id| h.has_id(id)) {
        h.click_id(id);
    }
    for e in &pack.chars {
        let c = e.w.as_str();
        assert!(name(&h, c).ends_with("trace: not tried, copy: not tried, from memory: not tried"), "{}", name(&h, c));
        assert!(name(&h, c).starts_with(&format!("{c}, {}. ", e.en)));
        wrote(&mut h, c, Skill::Trace, true);
        assert!(name(&h, c).ends_with("trace: done, copy: not tried, from memory: not tried"));
        wrote(&mut h, c, Skill::Copy, true);
        wrote(&mut h, c, Skill::Write, false);
        assert!(name(&h, c).ends_with("trace: done, copy: done, from memory: not right yet"));
        wrote(&mut h, c, Skill::Write, true);
        assert!(name(&h, c).ends_with("trace: done, copy: done, from memory: done"));
        assert_eq!(done(h.app().list(c)), 3);
    }
}

#[test]
fn only_results_for_writing_one_character_count() {
    let mut h = Host::new();
    for s in [Skill::Recognise, Skill::Recall, Skill::Component, Skill::Type] {
        wrote(&mut h, "買", s, true);
    }
    wrote(&mut h, "老師", Skill::Write, true);
    log(&mut h, Scored::new("a").word("買").skill(Skill::Write));
    assert_eq!(h.state(), "idle", "nothing for this map happened");
    log(&mut h, Scored::new("a").right(true).word("買").skill(Skill::Write).with("in", "買"));
    assert_eq!(h.app().own.keys().collect::<Vec<_>>(), ["買"]);
}

#[test]
fn the_newest_result_decides_and_the_steps_are_apart() {
    let mut h = Host::new();
    wrote(&mut h, "買", Skill::Write, true);
    assert_eq!(can(h.app().list("買")), [Can::Untried, Can::Untried, Can::Yes]);
    wrote(&mut h, "買", Skill::Write, false);
    assert_eq!(can(h.app().list("買")), [Can::Untried, Can::Untried, Can::NotYet]);
    wrote(&mut h, "買", Skill::Trace, true);
    assert_eq!(can(h.app().list("買")), [Can::Yes, Can::Untried, Can::NotYet]);
}

#[test]
fn lessons_are_named_only_by_citation() {
    let mut h = Host::with(lessons());
    h.click("Open the map");
    let cite = |book, lesson| Vx::citation(LessonRef { book, lesson }).to_string();
    let (a, b) = (cite(1, 4), cite(2, 1));
    let t = h.text();
    assert!(t.contains(&a) && t.contains(&b), "{t}");
    let rest = t.replace(&a, "").replace(&b, "");
    assert!(!rest.contains("Lesson") && !rest.contains("Book"), "{rest}");
    assert!(t.contains("Characters without a lesson"));
    open(&mut h, "桌");
    assert!(h.shows(&b));
    assert!(!h.text().replace(&b, "").contains("Lesson"));
    // Without lessons in the list, none is named.
    let mut h = Host::new();
    h.click("Open the map");
    assert!(!h.text().contains("Lesson") && !h.text().contains("Book"));
}

/// The characters of a lesson do not stand in the order in which the list gives them.
#[test]
fn the_order_in_a_lesson_is_not_the_order_of_the_list() {
    let h = Host::with(lessons());
    let of = |h: &Host| h.app().wall.groups[0].signs.iter().map(|i| h.app().wall.signs[*i].c.clone()).collect::<Vec<_>>();
    let mut sorted = of(&h);
    sorted.sort();
    assert_eq!(of(&h), sorted);
    assert_ne!(of(&h), ["買", "茶", "咖", "啡"]);
}

#[test]
fn the_learners_own_list_gives_the_characters() {
    let mut h = Host::with(lessons());
    h.click("Open the map");
    let all: BTreeSet<&str> = h.app().wall.signs.iter().map(|s| s.c.as_str()).collect();
    assert_eq!(all, BTreeSet::from(["買", "茶", "咖", "啡", "桌", "子", "貓"]));
    assert!(name(&h, "咖").starts_with("咖, 咖啡 coffee. "), "a part of a word shows the word: {}", name(&h, "咖"));
    wrote(&mut h, "永", Skill::Trace, true);
    assert!(h.shows("Other characters you have written"));
    assert!(name(&h, "永").contains("trace: done"));
}

#[test]
fn the_map_survives_a_reload_and_an_export() {
    let mut h = Host::new();
    wrote(&mut h, "買", Skill::Trace, true);
    wrote(&mut h, "買", Skill::Copy, true);
    wrote(&mut h, "水", Skill::Write, false);
    h.click("Started (2)");
    let (own, names) = (h.app().own.clone(), [name(&h, "買"), name(&h, "水")]);
    h.reload();
    assert_eq!(h.state(), "map-view");
    assert_eq!((&h.app().own, [name(&h, "買"), name(&h, "水")]), (&own, names));
    open(&mut h, "買");
    h.reload();
    assert_eq!(h.state(), "detail");
    let mut other = Host::new();
    other.import(&h.export());
    assert_eq!((other.state(), &other.app().own), ("detail", &own));
}

/// The log keeps only the newest results. A step stays done when its result leaves the log.
#[test]
fn a_step_stays_done_when_old_results_leave_the_log() {
    let mut h = Host::new();
    wrote(&mut h, "買", Skill::Trace, true);
    wrote(&mut h, "買", Skill::Copy, true);
    for _ in 0..30 {
        wrote(&mut h, "買", Skill::Write, true);
    }
    let kept = keep(&h.app().own);
    assert_eq!(kept["買"].len(), KEEP + 2);
    let log = h.store().log();
    for left in [0, 1, 20] {
        assert_eq!(done(&read(&log[32 - left..], &kept)["買"]), 3, "{left} results are left");
    }
}

#[test]
fn opening_a_character_shows_its_history() {
    let mut h = Host::new();
    wrote(&mut h, "買", Skill::Trace, true);
    h.now += 2.0 * 86_400_000.0;
    log(&mut h, Scored::new("a").right(false).word("買").skill(Skill::Write).error(ErrorType::Direction));
    open(&mut h, "買");
    assert_eq!(h.state(), "detail");
    let t = h.text();
    let part = t.split("History").nth(1).unwrap();
    let (new, old) = (part.find("From memory: wrong (direction). Other applet"), part.find("Traced: right"));
    assert!(new.is_some() && new < old, "{part}");
    assert!(part.contains("19 Dec") && part.contains("17 Dec"));
    assert!(t.contains("Next: copy it beside a model."));
}

#[test]
fn a_result_changes_the_ink_at_once() {
    let mut h = Host::new();
    wrote(&mut h, "買", Skill::Trace, true);
    assert_eq!(h.state(), "map-view", "the first result opens the map");
    assert_eq!(h.app().id("買").as_deref(), Some("c-0-0"), "the newest comes first");
    assert!(h.shows("買 (to buy). Traced. 1 of 3 steps is done."), "{}", h.text());
    wrote(&mut h, "買", Skill::Copy, true);
    open(&mut h, "買");
    assert_eq!(h.attr("big", "aria-label").unwrap(), "買, 2 of 3 steps done");
    wrote(&mut h, "買", Skill::Write, true);
    assert_eq!(h.attr("big", "aria-label").unwrap(), "買, 3 of 3 steps done");
    assert!(matches!(h.fx.last(), Some(Fx::Stamp { at, .. }) if at == "big"));
}

#[test]
fn without_results_it_says_what_to_do() {
    let mut h = Host::new();
    assert!(h.shows("There are no results yet") && h.shows("write them in another applet"));
    h.click("Open the map");
    assert!(h.shows("No results yet. Write a character in another applet"));
}

#[test]
fn the_example_is_not_taken_for_results() {
    let mut h = Host::new();
    h.click("See an example");
    assert!(h.shows("not your results"));
    h.click_id("c-0-0");
    h.click("Traced it");
    assert!(h.results().is_empty() && h.store().log().is_empty() && h.app().own.is_empty());
    h.reload();
    assert!(h.shows("not your results"));
    wrote(&mut h, "買", Skill::Trace, true);
    assert!(h.app().example.is_none(), "the first own result takes the place of the example");
}
