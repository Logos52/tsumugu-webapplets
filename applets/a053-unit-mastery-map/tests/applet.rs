use a053_unit_mastery_map::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

/// Goes through the example and then opens the learner's own map.
fn play(h: &mut Host) {
    tap(h, "See an example");
    h.wait(600.0);
    h.click_id("t-0-1");
    h.wait(700.0);
    for b in ["Right", "Right after a hint", "Wrong", "Right", "Right"] {
        tap(h, b);
        h.wait(300.0);
    }
    h.key("Escape");
    h.wait(300.0);
    h.key("ArrowRight");
    h.key("Enter");
    h.wait(300.0);
    tap(h, "All skills");
    h.click_id("t-4-1");
    h.wait(700.0);
    h.key("Escape");
    h.wait(300.0);
    tap(h, "Leave the example");
    h.key("Enter");
    h.wait(300.0);
    h.click_id("t-1-0");
    h.wait(300.0);
    tap(h, "All skills");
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
fn answer(h: &mut Host, w: &str, s: Skill, right: bool) {
    log(h, Scored::new(w).right(right).word(w).skill(s));
}

/// A list in which three lessons appear. The words stand in the order of the list.
fn lessons() -> Value {
    let item = |id: &str, w: &str, zy: &str, en: &str, b: u8, l: u8| json!({ "id": id, "hanzi": w, "zhuyin": zy, "gloss": en, "lesson": { "book": b, "lesson": l } });
    json!({ "vocab": { "version": 1, "source": "student", "items": [
        item("1", "買", "ㄇㄞˇ", "to buy", 1, 4),
        item("2", "茶", "ㄔㄚˊ", "tea", 1, 4),
        item("3", "咖啡", "ㄎㄚ ㄈㄟ", "coffee", 1, 4),
        item("4", "桌子", "ㄓㄨㄛ ˙ㄗ", "table", 2, 1),
        item("5", "椅子", "ㄧˇ ˙ㄗ", "chair", 2, 1),
        item("6", "水", "ㄕㄨㄟˇ", "water", 1, 2),
        { "id": "7", "hanzi": "貓", "zhuyin": "ㄇㄠ", "gloss": "cat" },
    ]}})
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

/// Every skill and every pattern of the packs gets answers that take it through all levels.
#[test]
fn each_skill_shows_one_of_four_levels() {
    let mut h = Host::new();
    let all: Vec<Skilled> = h.app().map.groups.iter().flat_map(|g| g.skills.clone()).collect();
    assert!(all.len() > 40, "{}", all.len());
    for s in &all {
        let name = s.key.trim_start_matches('/');
        let mut seen = BTreeSet::new();
        for n in 0..8 {
            let r = Scored::new("a").right(true);
            log(
                &mut h,
                match name.strip_prefix("pattern:") {
                    Some(p) => r.with("pattern", p),
                    None => r.with("skill", name),
                },
            );
            let id = h.app().id(&s.key).unwrap();
            let text = h.text_in(&id);
            let shown: Vec<&str> = LEVELS[1..].iter().copied().filter(|l| text.contains(l)).collect();
            assert_eq!(shown.len(), 1, "{name} after {} answers: {text}", n + 1);
            seen.insert(shown[0].to_string());
        }
        assert_eq!(seen.len(), 4, "{name} went through all four levels");
    }
    // And a skill without answers says so.
    let h = Host::with(lessons());
    assert_eq!(h.app().level("1-4/recall"), 0);
}

#[test]
fn levels_follow_the_last_ten_answers() {
    let mut h = Host::new();
    let level = |h: &Host| h.app().level("/recall");
    for (right, want) in [(false, 1), (true, 1), (true, 2), (true, 2), (true, 3), (true, 3), (true, 3), (true, 3), (true, 3), (true, 4)] {
        answer(&mut h, "桌子", Skill::Recall, right);
        assert_eq!(level(&h), want);
    }
    answer(&mut h, "桌子", Skill::Recall, false);
    assert_eq!(level(&h), 3, "a mistake lowers it");
    for _ in 0..10 {
        log(&mut h, Scored::new("a").right(true).skill(Skill::Recall).hints(1));
    }
    assert_eq!(level(&h), 1, "answers after a hint count half");
    // Results that are not scored do not count.
    log(&mut h, Scored::new("a").skill(Skill::Write));
    assert_eq!(h.app().level("/write"), 0);
}

#[test]
fn lessons_are_named_only_by_citation() {
    let mut h = Host::with(lessons());
    h.click("Open the map");
    let cite = |book, lesson| Vx::citation(LessonRef { book, lesson }).to_string();
    let (text, all) = (h.text(), [cite(1, 2), cite(1, 4), cite(2, 1)]);
    let mut rest = text.clone();
    for c in &all {
        assert_eq!(text.matches(c.as_str()).count(), 1, "{c}\n{text}");
        rest = rest.replace(c.as_str(), "");
    }
    for word in ["Lesson", "Book", "Unit"] {
        assert!(!rest.contains(word), "{word} stands outside a citation: {rest}");
    }
    // Opening a skill names its lesson the same way.
    let id = h.app().id("1-4/recall").unwrap();
    h.click_id(&id);
    assert!(h.shows(&all[1]));
    assert!(!h.text().replace(&all[1], "").contains("Lesson"));
}

#[test]
fn without_lessons_in_the_list_skills_are_grouped_by_kind() {
    let mut h = Host::new();
    h.click("Open the map");
    assert!(h.app().map.groups.iter().all(|g| matches!(g.head, Head::Name(_))));
    assert!(!h.text().contains("Lesson") && !h.text().contains("Book"));
    let shown = h.app().map.groups.iter().flat_map(|g| &g.skills).filter(|s| s.pattern.is_none()).count();
    let pack: Value = h.env().pack("lessons").unwrap();
    assert_eq!(shown, pack["skills"].as_array().unwrap().len(), "every skill of the pack has one square");
}

/// The map never lists the words of a lesson. An open skill shows only words that were
/// answered wrongly, and those by time.
#[test]
fn no_word_list_in_the_order_of_a_lesson() {
    let mut h = Host::with(lessons());
    h.click("Open the map");
    let words: Vec<Word> = h.env().words.clone();
    for w in &words {
        assert!(!h.text().contains(&w.w), "{}", w.w);
    }
    // In the order of the list, then the lesson is opened.
    for w in ["買", "茶", "咖啡"] {
        answer(&mut h, w, Skill::Recall, false);
    }
    let id = h.app().id("1-4/recall").unwrap();
    h.click_id(&id);
    let t = h.text();
    let at: Vec<usize> = ["咖啡", "茶", "買"].iter().map(|w| t.find(w).unwrap()).collect();
    assert!(at.is_sorted(), "the newest mistake comes first: {t}");
    answer(&mut h, "茶", Skill::Recall, true);
    assert!(!h.text().contains("茶"), "a word that went right is not listed");
    // The default map shows no word of the learner's list either, apart from the names of patterns.
    let mut h = Host::new();
    h.click("Open the map");
    let names: Vec<String> = h.app().map.groups.iter().flat_map(|g| &g.skills).map(|s| s.label.clone()).collect();
    let t = names.iter().fold(h.text(), |t, n| t.replace(n.as_str(), ""));
    assert!(!t.chars().any(ts_kit::lang::script::is_han), "{t}");
}

#[test]
fn a_result_counts_for_the_lessons_of_its_word() {
    let mut h = Host::with(lessons());
    answer(&mut h, "桌子", Skill::Recall, true);
    log(&mut h, Scored::new("a").right(true).word("桌").skill(Skill::Write).with("in", "桌子"));
    log(&mut h, Scored::new("a").right(true).word("茶").skill(Skill::Copy));
    log(&mut h, Scored::new("a").right(true).word("椅").skill(Skill::Trace));
    log(&mut h, Scored::new("a").right(true).word("貓").skill(Skill::Listen));
    log(&mut h, Scored::new("a").right(true).skill(Skill::Grammar).with("pattern", "ba"));
    let have: Vec<&str> = h.app().own.keys().map(String::as_str).collect();
    assert_eq!(have, ["/grammar", "/listen", "/pattern:ba", "1-4/copy", "2-1/recall", "2-1/trace", "2-1/write"]);
}

#[test]
fn opening_a_skill_shows_its_results_over_time() {
    let mut h = Host::new();
    answer(&mut h, "桌子", Skill::Recall, true);
    answer(&mut h, "椅子", Skill::Recall, true);
    h.now += 3.0 * 86_400_000.0;
    answer(&mut h, "桌子", Skill::Recall, false);
    answer(&mut h, "椅子", Skill::Recall, true);
    let id = h.app().id("/recall").unwrap();
    h.click_id(&id);
    assert_eq!(h.state(), "skill-detail");
    let said = h.attr("chart", "aria-label").unwrap();
    assert_eq!(said, "The last 4 answers, oldest first: right, attempted; right, attempted; wrong, familiar; right, familiar.");
    let t = h.text().replace('\n', " ");
    assert!(t.contains("20 Dec") && t.contains("1 of 2 right") && t.contains("17 Dec") && t.contains("2 of 2 right"), "{t}");
    assert!(t.find("20 Dec") < t.find("17 Dec"));
    assert!(t.contains("Words to look at again") && t.contains("table; desk"));
}

#[test]
fn a_result_fills_the_square_at_once() {
    let mut h = Host::new();
    assert_eq!(h.state(), "idle");
    answer(&mut h, "桌子", Skill::Recall, true);
    assert_eq!(h.state(), "map-view", "the first result opens the map");
    let id = h.app().id("/recall").unwrap();
    assert!(h.text_in(&id).contains("Attempted"));
    assert!(matches!(h.fx.last(), Some(Fx::Float { at, text, .. }) if *at == id && text == "Attempted"));
    assert!(h.shows("Up to attempted."));
    h.click_id(&id);
    for _ in 0..2 {
        answer(&mut h, "桌子", Skill::Recall, true);
    }
    assert_eq!(h.text_in("level").trim(), "Familiar");
}

#[test]
fn the_map_survives_a_reload_and_an_export() {
    let mut h = Host::with(lessons());
    for right in [true, true, false, true] {
        answer(&mut h, "桌子", Skill::Recall, right);
    }
    let (own, text) = (h.app().own.clone(), h.text().replace("Recall", ""));
    h.reload();
    assert_eq!(h.app().own, own);
    assert!(text.contains("Familiar") && h.text().contains("Familiar"));
    let mut other = Host::with(lessons());
    other.import(&h.export());
    assert_eq!(other.app().own, own);
}

/// The log keeps only the newest results. The level does not fall when old ones leave it.
#[test]
fn a_level_stays_when_old_results_leave_the_log() {
    let mut h = Host::new();
    for _ in 0..8 {
        answer(&mut h, "桌子", Skill::Recall, true);
    }
    assert_eq!(h.app().level("/recall"), 4);
    let kept = keep(&h.app().own);
    let log = h.store().log();
    for left in [0, 1, 5] {
        let after = h.app().map.read(&log[8 - left..], &kept);
        assert_eq!((after["/recall"].len(), level(&after["/recall"])), (8, 4), "{left} results are left");
    }
}

#[test]
fn without_results_it_says_what_to_do() {
    let mut h = Host::new();
    assert!(h.shows("There are no results yet") && h.shows("do a round in another applet"));
    h.click("Open the map");
    assert!(h.shows("No results yet. Do a round in another applet"));
}

#[test]
fn the_example_is_not_taken_for_results() {
    for cfg in [json!({}), lessons()] {
        let mut h = Host::with(cfg);
        h.click("See an example");
        assert!(h.shows("not your results") && h.shows("Proficient"));
        h.click_id("t-0-0");
        h.click("Wrong");
        assert!(h.results().is_empty() && h.store().log().is_empty() && h.app().own.is_empty());
        h.reload();
        assert!(h.shows("not your results"));
        answer(&mut h, "水", Skill::Recall, true);
        assert!(h.app().example.is_none(), "the first own result takes the place of the example");
    }
}

#[test]
fn many_lessons_come_a_few_at_a_time() {
    let w = ["買", "茶", "水", "貓", "狗", "紙"];
    let items: Vec<Value> = w
        .iter()
        .enumerate()
        .map(|(i, w)| json!({ "id": i.to_string(), "hanzi": w, "gloss": "word", "lesson": { "book": 1, "lesson": i + 1 } }))
        .collect();
    let mut h = Host::with(json!({ "vocab": { "version": 1, "source": "student", "items": items } }));
    h.click("See an example");
    h.wait(500.0);
    assert_eq!(h.text().matches("Aligned with").count(), 4);
    h.click("Show 2 more lessons");
    assert_eq!(h.text().matches("Aligned with").count(), 6);
    assert!(!h.has_id("more"));
    h.wait(300.0);
    h.click_id("t-1-0");
    h.wait(300.0);
    h.keep("play-lessons");
}
