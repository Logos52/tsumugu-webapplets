use a019_tap_to_gloss_reader::*;
use ts_kit::host::{TestHost, all, shared_checks};
use ts_kit::prelude::*;
use ts_kit::sched::known::coverage;

type Host = TestHost<App>;

/// Every word of the text on the screen: id, characters, class names, and all it shows.
fn words(h: &Host) -> Vec<(String, String, String, String)> {
    let t = h.view();
    all(&t)
        .into_iter()
        .filter(|(_, e)| e.get("data-word").is_some())
        .map(|(_, e)| {
            let seen = e.kids.iter().map(shape).collect::<String>();
            (e.get("id").unwrap_or_default().into(), e.get("data-word").unwrap().into(), e.class.clone(), seen)
        })
        .collect()
}
/// Text with the classes around it, hidden parts included.
fn shape<M>(n: &Node<M>) -> String {
    match n {
        Node::Empty => String::new(),
        Node::Text(s) => s.to_string(),
        Node::El(e) => format!("<{}{}>", e.class, e.kids.iter().map(shape).collect::<String>()),
    }
}
fn reads(class: &str) -> Status {
    let has = |c: &str| class.split(' ').any(|x| x == c);
    match (has("st-new"), has("st-learning"), has("st-known")) {
        (true, false, false) => Status::New,
        (false, true, false) => Status::Learning,
        (false, false, true) => Status::Known,
        _ => panic!("a word has no clear status: {class:?}"),
    }
}
fn mark(h: &mut Host, w: &str, as_: &str) {
    h.tap_word(w);
    h.wait(PAUSE);
    press(h, as_);
    press(h, "Close");
}

/// The browser replays these steps at full speed, and a step that leaves the state as it is
/// gives it nothing to wait for. A learner needs longer than this between two presses.
const PAUSE: f64 = 250.0;
fn press(h: &mut Host, name: &str) {
    h.click(name);
    h.wait(PAUSE);
}

fn play(h: &mut Host) {
    h.key("Enter");
    h.wait(PAUSE);
    h.tap_word("早餐");
    h.wait(PAUSE);
    press(h, "Hear 早餐");
    press(h, "Learning");
    press(h, "Pinyin");
    h.key("Escape");
    h.wait(PAUSE);
    mark(h, "了", "Known");
    mark(h, "我", "Known");
    mark(h, "車站", "Learning");
    mark(h, "車站", "New");
    press(h, "Hide English");
    press(h, "Show English");
    press(h, "Listen");
    h.wait(3000.0);
    press(h, "Stop");
    h.key(" ");
    h.settle(30_000.0);
    press(h, "All texts");
    press(h, "How I get to school");
    press(h, "All texts");
    press(h, "A rainy morning");
    h.key("Enter");
    h.wait(PAUSE);
    assert_eq!(h.state(), "done");
    press(h, "Read this one again");
    press(h, "I have read it");
    press(h, "All texts");
    h.key("Enter");
    h.wait(PAUSE);
    press(h, "I have read it");
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

/// The browser check measures the time. Here: the card opens with the tap itself, with the
/// meaning on it, for every word of every text, and nothing else is different.
#[test]
fn a_tap_opens_the_dictionary_card_and_does_nothing_else() {
    let mut h = Host::new();
    h.strict = false;
    for t in h.app().texts.clone() {
        h.msg(Msg::Open(t.id.clone()));
        let mut seen = BTreeSet::new();
        for w in t.words().filter(|w| seen.insert(w.to_string())) {
            let before = (h.text(), words(&h), h.app().save(), h.store().words(), h.store().reviews(), h.played.len(), h.sfx.len());
            assert_eq!(h.state(), "reading");
            h.tap_word(w);
            assert_eq!(h.card().as_deref(), Some(w), "the card is there at once");
            assert_eq!(h.state(), "popup-open");
            assert!(!h.all_text().contains("not in the dictionary"), "{w} has a meaning");
            let after = (h.text(), words(&h), h.app().save(), h.store().words(), h.store().reviews(), h.played.len(), h.sfx.len());
            assert_eq!(before, after, "the tap on {w} did something else");
            h.key("Escape");
            assert_eq!(h.card(), None);
        }
        h.check_screen();
    }
    assert!(h.results().is_empty() && h.completes().is_empty());
}

/// For every word of every text: all its occurrences change, no other word does, the shared
/// record has the new status, and the counts above the text follow.
#[test]
fn changing_a_status_updates_every_occurrence_and_the_shared_store() {
    let mut h = Host::new();
    h.strict = false;
    let mut many = 0;
    for t in h.app().texts.clone() {
        h.msg(Msg::Open(t.id.clone()));
        let each: BTreeSet<&str> = t.words().collect();
        for (n, w) in each.into_iter().enumerate() {
            let (name, want) = [("Known", Status::Known), ("Learning", Status::Learning), ("New", Status::New)][n % 3];
            let before = words(&h);
            h.tap_word(w);
            h.click(name);
            assert_eq!(h.state(), "status-changed");
            assert_eq!(h.store().word(w).status, Some(want), "the shared record of {w}");
            h.click("Close");
            assert_eq!(h.state(), "reading");
            let after = words(&h);
            let here = after.iter().filter(|x| x.1 == w).count();
            assert_eq!(here, t.words().filter(|x| *x == w).count(), "{w} is on the screen as often as in the text");
            many += usize::from(here > 1);
            for (b, a) in before.iter().zip(&after) {
                let want = if a.1 == w { want } else { reads(&b.2) };
                assert_eq!(reads(&a.2), want, "{} at {}", a.1, a.0);
            }
            let known = after.iter().filter(|x| reads(&x.2) == Status::Known).count();
            assert_eq!(t.tally(&h.store().words()).coverage(), coverage(known, after.len()));
            assert!(h.shows(&format!("Known{known}")), "the count of known words");
        }
    }
    assert!(many > 30, "only {many} words occurred more than once");
    // A card that was opened and closed again without a choice changes nothing.
    h.tap_word("我");
    h.key("Escape");
    assert_eq!(h.state(), "reading");
}

#[test]
fn another_applet_changes_a_status() {
    let mut h = Host::new();
    h.key("Enter");
    h.store().set_word("雨", |n| n.status = Some(Status::Known));
    assert!(words(&h).iter().filter(|w| w.1 == "雨").all(|w| reads(&w.2) == Status::Known));
}

/// The card has three choices of reading for the word. Only this word changes.
#[test]
fn the_reading_toggle_changes_only_the_tapped_word() {
    let mut h = Host::new();
    h.strict = false;
    for t in h.app().texts.clone() {
        h.msg(Msg::Open(t.id.clone()));
        for (w, aid, other) in [(t.words().next().unwrap(), "Pinyin", "Zhuyin"), (t.words().last().unwrap(), "None", "Zhuyin")] {
            let before = words(&h);
            h.tap_word(w);
            h.click(aid);
            h.key("Escape");
            let after = words(&h);
            assert_eq!(before.len(), after.len());
            for (b, a) in before.iter().zip(&after) {
                if a.1 == w {
                    assert_ne!(b.3, a.3, "{w} shows {aid}");
                } else {
                    assert_eq!(b, a, "{} changed with {w}", a.1);
                }
            }
            h.tap_word(w);
            h.click(other);
            h.key("Escape");
            assert_eq!(words(&h), before, "and back again");
        }
    }
}

#[test]
fn finishing_a_text_sends_one_result() {
    let mut h = Host::new();
    h.click("Read: A rainy morning");
    mark(&mut h, "我", "Known");
    assert!(h.results().is_empty(), "marking a word is not an answer");
    h.wait(4000.0);
    h.click("I have read it");
    assert_eq!((h.results().len(), h.completes().len()), (1, 1));
    let r = h.last();
    assert_eq!((r.item_id.as_str(), r.skill(), r.correct), ("p01", Some(Skill::Read), None));
    assert!(r.duration_ms.unwrap() >= 4000.0);
    let d = r.detail.as_ref().unwrap();
    let t = h.app().texts.iter().find(|t| t.id == "p01").unwrap();
    let mine = t.words().filter(|w| *w == "我").count();
    assert_eq!((d["words"].clone(), d["known"].clone()), (json!(t.words().count()), json!(mine)));
    assert_eq!(h.completes()[0]["words"], d["words"]);
    h.click("All texts");
    assert!(h.shows("Read: At the night market"), "the next text that was not read comes first");
}

#[test]
fn the_last_screen_lists_the_words_in_learning() {
    let mut h = Host::new();
    h.key("Enter");
    mark(&mut h, "傘", "Learning");
    h.click("I have read it");
    assert!(h.shows("Words you are learning") && h.shows("傘") && h.shows("umbrella"));
    mark(&mut h, "傘", "Known");
    assert_eq!(h.state(), "done");
    assert!(!h.shows("Words you are learning"));
}

#[test]
fn the_sentence_that_sounds_is_marked() {
    let mut h = Host::new();
    h.key("Enter");
    h.key(" ");
    h.wait(10.0);
    let lit = |h: &Host| {
        let t = h.view();
        let n: Vec<bool> =
            all(&t).iter().filter(|(_, e)| e.class.split(' ').any(|c| c == "sent")).map(|(_, e)| e.class.contains("now")).collect();
        n
    };
    assert_eq!(lit(&h), [true, false, false, false]);
    h.wait(4000.0);
    assert_eq!(lit(&h), [false, true, false, false]);
    h.settle(60_000.0);
    assert_eq!(lit(&h), [false; 4]);
}

fn story(id: &str, source: &str, zh: &str) -> Value {
    json!({ "id": id, "title": ["下雨", "天"], "title_en": format!("Story {id}"), "level": 1, "source": source,
        "lines": [{ "t": [zh, "很", "大", "。"], "en": "The rain is heavy." }], "questions": [], "statements": [], "events": [] })
}

#[test]
fn stories_of_the_host_page_are_added() {
    let pack = json!({ "version": 1, "stories": [story("a", "original", "雨"), story("b", "textbook", "雨")] });
    let mut h = Host::with(json!({ "packs": { "stories": pack.clone() } }));
    assert!(h.shows("Story a") && h.shows("A rainy morning"));
    assert!(!h.shows("Story b"), "sentences of a textbook are not shown");
    h.click("Story a");
    h.tap_word("雨");
    assert_eq!(h.state(), "popup-open");
    h.key("Escape");
    // From an address they come a moment later, and a text that was open is open again.
    let mut h = Host::with(json!({ "packs": { "stories": "https://host.example/stories.json" } }));
    assert!(!h.shows("Story a") && h.shows("A rainy morning"));
    h.answer(Ok(&pack.to_string()));
    h.click("Story a");
    h.reload();
    assert_eq!(h.state(), "idle");
    h.answer(Ok(&pack.to_string()));
    assert_eq!(h.state(), "reading");
}

#[test]
fn bad_stories_leave_the_passages_readable() {
    for bad in [json!({ "version": 1 }), json!({ "version": 1, "stories": [story("a", "original", "\u{9a6c}")] })] {
        let mut h = Host::with(json!({ "packs": { "stories": bad } }));
        assert_eq!(h.errors().len(), 1);
        assert_eq!(h.errors()[0].code, ErrorCode::MissingPack);
        assert!(h.shows("The stories of this page could not be loaded"));
        h.key("Enter");
        assert_eq!(h.state(), "reading");
    }
}

#[test]
fn a_reload_keeps_the_text_and_the_choices() {
    let mut h = Host::new();
    h.click("Moving the desk");
    h.click("Hide English");
    mark(&mut h, "桌子", "Known");
    h.reload();
    assert_eq!(h.state(), "reading");
    assert!(h.shows("Moving the desk") && h.shows("Show English"));
    assert!(words(&h).iter().filter(|w| w.1 == "桌子").all(|w| reads(&w.2) == Status::Known));
}
