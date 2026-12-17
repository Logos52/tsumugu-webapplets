use a036_coverage_meter::texts::{Text, is_word};
use a036_coverage_meter::*;
use ts_kit::host::{TestHost, all, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

const LEVELS: [(&str, Status); 3] = [("Known", Status::Known), ("Learning", Status::Learning), ("New", Status::New)];

/// Ids, characters and class names of the words in the text on the screen.
fn words(h: &Host) -> Vec<(String, String, String)> {
    let t = h.view();
    let in_text = |e: &El<_>| e.get("data-word").is_some() && e.get("id").is_some_and(|i| i.starts_with('w'));
    all(&t)
        .into_iter()
        .filter(|(_, e)| in_text(e))
        .map(|(_, e)| (e.get("id").unwrap().into(), e.get("data-word").unwrap().into(), e.class.clone()))
        .collect()
}
fn is_marked(class: &str) -> bool {
    class.split(' ').any(|c| c == "mark")
}
/// Counts by hand, without the functions of the applet.
fn by_hand(h: &Host, t: &Text) -> (usize, usize) {
    let notes = h.store().words();
    let toks: Vec<&Tok> = t.lines.iter().flat_map(|l| &l.t).filter(|t| !t.is_punct()).collect();
    let known = toks.iter().filter(|t| notes.get(&t.w).and_then(|n| n.status) == Some(Status::Known)).count();
    (known, toks.len())
}
fn check_meter(h: &Host, t: &Text) {
    let (known, n) = by_hand(h, t);
    assert_eq!(h.text_in("share"), format!("{}%", known * 100 / n), "{}", t.id);
    assert_eq!(h.text_in("count"), format!("{known} of {n} words known"), "{}", t.id);
    let view = h.view();
    let bars: Vec<String> =
        all(&view).iter().filter(|(_, e)| e.class == "gauge").filter_map(|(_, e)| e.kids[0].el().map(|b| b.style.clone())).collect();
    assert_eq!(bars, [format!("transform:scaleX({:.4})", known as f64 / n as f64)]);
}
/// A text of a few words that are in the dictionary, put together by a program.
fn own(h: &Host) -> String {
    let w: Vec<&str> = ["桌子", "車站", "書", "故事", "雨"].into_iter().filter(|w| h.env().lex.contains(w)).collect();
    assert_eq!(w.len(), 5);
    format!("{}、{}，{}。2026 {}！\n{}{}", w[0], w[1], w[0], w[2], w[3], w[4])
}

/// The browser replays these steps at full speed, and a step that leaves the state as it is
/// gives it nothing to wait for. A learner needs longer than this between two presses.
const PAUSE: f64 = 250.0;
fn press(h: &mut Host, name: &str) {
    h.click(name);
    h.wait(PAUSE);
}
fn press_id(h: &mut Host, id: &str) {
    h.click_id(id);
    h.wait(PAUSE);
}

fn play(h: &mut Host) {
    h.key("Enter");
    h.wait(PAUSE);
    assert_eq!(h.app().text().unwrap().id, "p01", "the first of the easy ones");
    h.tap_word("早餐");
    h.wait(PAUSE);
    press(h, "Known");
    press(h, "Learning");
    h.key("Escape");
    h.wait(PAUSE);
    for _ in 0..3 {
        press_id(h, "know-0");
    }
    press(h, "Show all");
    press(h, "Show fewer words");
    press(h, "Compare the texts");
    press(h, "Paste your own text");
    press(h, "All texts");
    press(h, "Paste your own text");
    h.type_into("Chinese text", "12345");
    h.wait(PAUSE);
    press(h, "Measure this text");
    let text = own(h);
    h.type_into("Chinese text", &text);
    h.wait(PAUSE);
    h.type_into("Title or source", "A list of words");
    h.wait(PAUSE);
    h.key("Enter");
    h.wait(PAUSE);
    for _ in 0..5 {
        press_id(h, "know-0");
    }
    press(h, "Remove this text");
    press(h, "How I get to school");
    press_id(h, "know-0");
    press(h, "All texts");
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

/// For every text, with statuses spread over its words: the number, the count beside it and
/// the bar are the known tokens over all tokens, and a word that occurs twice counts twice.
#[test]
fn coverage_is_known_word_tokens_over_all_word_tokens() {
    let mut h = Host::new();
    h.strict = false;
    for t in h.app().texts.clone() {
        h.msg(Msg::Open(t.id.clone()));
        check_meter(&h, &t);
        let each: BTreeSet<&str> = t.words().collect();
        for (i, w) in each.iter().enumerate() {
            h.store().set_word(w, |n| n.status = Some(LEVELS[(i + t.lines.len()) % 3].1));
        }
        check_meter(&h, &t);
        let (known, n) = by_hand(&h, &t);
        assert!(known > 0 && known < n);
        let many = t.words().find(|w| t.places(w).len() > 1).expect("a word that occurs twice").to_string();
        h.store().set_word(&many, |n| n.status = Some(Status::New));
        let before = by_hand(&h, &t).0;
        h.store().set_word(&many, |n| n.status = Some(Status::Known));
        assert_eq!(by_hand(&h, &t).0, before + t.places(&many).len());
        check_meter(&h, &t);
        h.msg(Msg::Texts);
        let (known, n) = by_hand(&h, &t);
        let name = format!("{}, {}, {}% known", t.title, texts::facts(&t), known * 100 / n);
        assert!(h.controls().contains(&name), "the list says the same: {name}");
    }
}

/// The words of a pasted text come from segmentation, and are counted as words.
#[test]
fn a_pasted_text_is_cut_into_words() {
    let mut h = Host::new();
    let text = own(&h);
    h.click("Paste your own text");
    h.type_into("Chinese text", &text);
    h.click("Measure this text");
    assert_eq!(h.state(), "meter-shown");
    let t = h.app().text().unwrap().clone();
    assert_eq!(t.words().collect::<Vec<_>>(), ["桌子", "車站", "桌子", "書", "故事", "雨"], "a number is not a word to learn");
    assert_eq!(t.lines.len(), 3, "two sentences and a second line");
    h.tap_word("桌子");
    h.click("Known");
    assert_eq!(h.text_in("share"), "33%");
    h.reload();
    assert_eq!((h.state(), h.text_in("share").as_str()), ("meter-shown", "33%"));
}

#[test]
fn texts_that_cannot_be_used_are_refused_with_the_reason() {
    let mut h = Host::new();
    h.click("Paste your own text");
    for (text, why) in [("hello", "no Chinese"), ("\u{9a6c}\u{4e66}", "Simplified"), (&"書".repeat(1001), "at most 1000")] {
        h.type_into("Chinese text", text);
        h.click("Measure this text");
        assert_eq!(h.state(), "idle");
        assert!(h.text_in("problem").contains(why), "{}", h.text_in("problem"));
    }
}

/// For every text and every status: exactly the words that are not known are coloured.
#[test]
fn unknown_words_are_highlighted() {
    let mut h = Host::new();
    h.strict = false;
    for t in h.app().texts.clone() {
        for w in t.words() {
            h.store().set_word(w, |n| n.status = None);
        }
        h.msg(Msg::Open(t.id.clone()));
        let shown = words(&h);
        assert_eq!(shown.len(), t.words().count());
        assert!(shown.iter().all(|w| is_marked(&w.2)), "at first every word is unknown");
        let each: BTreeSet<&str> = t.words().collect();
        for (i, w) in each.iter().enumerate() {
            h.store().set_word(w, |n| n.status = Some(LEVELS[i % 3].1));
        }
        for (_, w, class) in words(&h) {
            assert_eq!(is_marked(&class), h.store().word(&w).status != Some(Status::Known), "{w}: {class}");
        }
        // The list under the text has the same words, each once.
        let list = unknown(&t, &h.store().words());
        let marked: BTreeSet<String> = words(&h).into_iter().filter(|w| is_marked(&w.2)).map(|w| w.1).collect();
        assert_eq!(list.iter().map(|x| x.tok.w.clone()).collect::<BTreeSet<_>>(), marked);
        assert!(list.windows(2).all(|x| x[0].times >= x[1].times));
    }
}

/// On the card, for every word of every text. The page is never loaded again.
#[test]
fn changing_a_status_updates_the_percentage_without_a_reload() {
    let mut h = Host::new();
    h.strict = false;
    for t in h.app().texts.clone() {
        h.msg(Msg::Open(t.id.clone()));
        let each: BTreeSet<&str> = t.words().collect();
        for w in each {
            h.tap_word(w);
            h.click("Known");
            assert_eq!(h.store().word(w).status, Some(Status::Known));
            check_meter(&h, &t);
            h.key("Escape");
        }
        assert_eq!(h.text_in("share"), "100%");
        assert!(h.shows("You know enough of the words"));
        // Down again, and from new to learning, which is not known either.
        let w = t.words().next().unwrap();
        for (name, status) in LEVELS.iter().chain(&LEVELS) {
            h.tap_word(w);
            h.click(name);
            assert_eq!(h.store().word(w).status, Some(*status));
            check_meter(&h, &t);
            h.key("Escape");
        }
    }
    assert_eq!(h.ready(), 1);
}

#[test]
fn the_list_moves_the_meter_and_says_how_far_it_is() {
    let mut h = Host::new();
    h.key("Enter");
    let t = h.app().text().unwrap().clone();
    let mut left = unknown(&t, &h.store().words()).len();
    while h.has_id("know-0") {
        let n = t.tally(&h.store().words());
        let list = unknown(&t, &h.store().words());
        let need = missing(&n, &list);
        let sum = |k: usize| n.known + list.iter().take(k).map(|x| x.times).sum::<usize>();
        assert!(sum(need) as f64 >= ENOUGH * n.all() as f64);
        assert!(need == 0 || (sum(need - 1) as f64) < ENOUGH * n.all() as f64);
        let had = h.sfx.len();
        h.click_id("know-0");
        assert!(h.sfx.len() > had, "every press is heard");
        assert_eq!(h.store().word(&list[0].tok.w).status, Some(Status::Known));
        check_meter(&h, &t);
        left -= 1;
        assert_eq!(unknown(&t, &h.store().words()).len(), left);
        assert_eq!(h.focused(), Some(if left == 0 { "back" } else { "know-0" }), "the keyboard stays in the list");
    }
    assert!(t.lines.iter().flat_map(|l| &l.t).filter(|t| is_word(t)).count() > left);
    assert!(h.results().is_empty(), "marking a word is not an answer");
}

#[test]
fn the_text_with_the_most_known_words_comes_first() {
    let mut h = Host::new();
    let t = h.app().texts.iter().find(|t| t.id == "p07").unwrap().clone();
    for w in t.words().take(12) {
        h.store().set_word(w, |n| n.status = Some(Status::Known));
    }
    let notes = h.store().words();
    let order = h.app().sorted(&notes).iter().map(|(_, n)| n.coverage()).collect::<Vec<_>>();
    assert!(order.windows(2).all(|x| x[0] >= x[1]));
    assert_eq!(h.app().sorted(&notes)[0].0.id, "p07");
    h.key("Enter");
    assert_eq!(h.app().text().unwrap().id, "p07");
}

#[test]
fn stories_of_the_host_page_are_measured_too() {
    let story = |id: &str, source: &str| {
        json!({ "id": id, "title": ["雨"], "title_en": format!("Story {id}"), "level": 1, "source": source,
            "lines": [{ "t": ["雨", "很", "大", "。"], "en": "The rain is heavy." }], "questions": [], "statements": [], "events": [] })
    };
    let pack = json!({ "version": 1, "stories": [story("a", "original"), story("b", "textbook")] });
    let mut h = Host::with(json!({ "packs": { "stories": "https://host.example/stories.json" } }));
    h.answer(Ok(&pack.to_string()));
    assert!(h.shows("Story a") && !h.shows("Story b"));
    h.click("Story a, Level 1");
    assert_eq!(h.text_in("count"), "0 of 3 words known");
    let mut h = Host::with(json!({ "packs": { "stories": { "version": 1 } } }));
    assert!(h.shows("The stories of this page could not be loaded"));
    h.key("Enter");
    assert_eq!(h.state(), "meter-shown");
}
