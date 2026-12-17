use a022_sentence_mining_capture::texts::{Text, is_word};
use a022_sentence_mining_capture::*;
use ts_kit::host::{TestHost, all, shared_checks};
use ts_kit::lang::syllable::parse_zhuyin;
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn open(h: &mut Host, id: &str) -> Text {
    h.msg(Msg::Open(id.into()));
    h.app().text().unwrap().clone()
}
fn cards(h: &Host) -> Vec<OwnCard> {
    h.store().cards().to_vec()
}
/// Place of the first word of a sentence with these characters.
fn at(h: &Host, w: &str) -> String {
    let k = h.app().sentence().unwrap().t.iter().position(|t| t.w == w).unwrap();
    format!("pick-{k}")
}
/// Words of the dictionary in a row, so the test needs no sentence of its own.
fn own(h: &Host) -> String {
    let w: Vec<&str> = ["車站", "桌子", "雨"].into_iter().filter(|w| h.env().lex.contains(w)).collect();
    assert_eq!(w.len(), 3);
    format!("{}，{}。{}！", w[0], w[1], w[2])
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
    press(h, "Listen");
    h.wait(4000.0);
    press_id(h, "line-1");
    press_id(h, "pick-3");
    press(h, "Choose another word");
    press_id(h, "line-2");
    press_id(h, "pick-2");
    press(h, "Hear the sentence");
    h.type_into("Meaning", "station");
    h.wait(PAUSE);
    h.key("Enter");
    h.wait(PAUSE);
    press(h, "Take another sentence");
    press_id(h, "line-0");
    press_id(h, "pick-0");
    press_id(h, "longer");
    press_id(h, "shorter");
    press(h, "Save the card");
    press_id(h, "delete-1");
    press(h, "Put it back");
    press_id(h, "next");
    press(h, "Paste your own text");
    h.type_into("Chinese text", "hello");
    h.wait(PAUSE);
    press(h, "Use this text");
    let text = own(h);
    h.type_into("Chinese text", &text);
    h.wait(PAUSE);
    h.type_into("Title or source", "A list of words");
    h.wait(PAUSE);
    press(h, "Use this text");
    press_id(h, "line-0");
    press_id(h, "pick-2");
    press(h, "Save the card");
    press(h, "All texts");
    press(h, "Your cards");
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

/// For every word of every sentence of every text. The audio is at a known place.
#[test]
fn a_captured_card_stores_sentence_word_source_and_audio_time() {
    let mut h = Host::new();
    h.strict = false;
    let mut n = 0;
    for id in h.app().texts.iter().map(|t| t.id.clone()).collect::<Vec<_>>() {
        let t = open(&mut h, &id);
        for (i, l) in t.lines.iter().enumerate() {
            let mut seen = BTreeSet::new();
            for (k, w) in l.t.iter().enumerate().filter(|(_, w)| is_word(w)) {
                if !seen.insert(&w.w) {
                    continue;
                }
                h.msg(Msg::Open(id.clone()));
                h.click("Listen");
                // Until the sentence has begun to sound.
                let start = h.now;
                while !(h.app().speaker.clip == i && h.now > start) {
                    h.wait(100.0);
                }
                let heard = (h.now - start) / 1000.0;
                h.click_id(&format!("line-{i}"));
                assert!(!h.app().speaker.on, "the audio stops");
                h.click_id(&format!("pick-{k}"));
                assert_eq!(h.state(), "captured");
                assert_eq!(h.app().problem(), None, "{} in {}", w.w, l.zh);
                h.click("Save the card");
                assert_eq!(h.state(), "saved");
                let id = card_id(&w.w, &l.zh);
                let all = cards(&h);
                let c = all.iter().find(|c| c.id == id).expect("the card is kept");
                assert_eq!((c.kind.as_str(), c.w.as_str()), ("sentence", w.w.as_str()));
                assert_eq!(c.sentence.as_deref(), Some(l.zh.as_str()));
                assert_eq!(c.sentence_en.as_deref(), Some(l.en.as_str()));
                assert_eq!(c.source.as_deref(), Some(t.title.as_str()));
                let at = c.audio_at.expect("the audio was playing");
                assert!(at <= heard && heard - at < 0.25, "the sentence began at {at}, heard at {heard}");
                assert!((i == 0) == (at == 0.0));
                assert!(!c.en.is_empty() && parse_zhuyin(&c.zy).is_some() && !c.py.is_empty() && !c.made.is_empty());
                n += 1;
            }
        }
    }
    assert_eq!(cards(&h).len(), n, "every card has its own id");
    assert_eq!(h.results().len(), n, "one result for each card");
    assert!(n > 300, "only {n} words");
}

#[test]
fn without_audio_the_card_has_no_time() {
    let mut h = Host::new();
    open(&mut h, "p02");
    h.click_id("line-0");
    h.click_id("pick-0");
    h.click("Save the card");
    assert_eq!(cards(&h)[0].audio_at, None);
    assert!(!h.shows("in the audio"));
}

/// A sentence that is pressed before the audio reaches it gets the place where the audio is.
#[test]
fn a_sentence_ahead_of_the_audio_gets_the_time_of_the_press() {
    let mut h = Host::new();
    open(&mut h, "p01");
    h.click("Listen");
    h.wait(1500.0);
    h.click_id("line-3");
    assert!(h.shows("0:01 in the audio"));
    h.reload();
    h.click_id("pick-0");
    h.click("Save the card");
    assert_eq!(cards(&h)[0].audio_at, Some(1.5));
}

/// Every text is marked as a textbook text in turn.
#[test]
fn capture_is_disabled_on_textbook_content() {
    let ids: Vec<String> = Host::new().app().texts.iter().map(|t| t.id.clone()).collect();
    for id in &ids {
        let mut h = Host::with(json!({ "options": { "sources": { id.as_str(): "textbook" } } }));
        let t = open(&mut h, id);
        assert_eq!(h.state(), "selecting");
        let why = h.text_in("closed");
        assert!(why.contains("It comes from a textbook") && why.contains("choose another text"), "it says why: {why}");
        for i in 0..t.lines.len() {
            assert!(!h.has_id(&format!("line-{i}")), "no sentence can be pressed");
            // Not even a message that comes from nowhere opens one.
            h.msg(Msg::Line(i));
            h.msg(Msg::Word(0));
            h.msg(Msg::Save);
        }
        assert_eq!(h.state(), "selecting");
        assert!(cards(&h).is_empty() && h.results().is_empty());
        // It can still be read, with the dictionary.
        h.tap_word(t.words().next().unwrap());
        assert!(h.card().is_some());
        h.key("Escape");
        // Pasting its sentences does not open a way round.
        h.click("All texts");
        h.click("Paste your own text");
        h.type_into("Chinese text", &t.lines[1].zh);
        h.click("Use this text");
        assert!(h.has_id("closed") && !h.has_id("line-0"));
        // The other texts are open.
        let other = ids.iter().find(|x| *x != id).unwrap();
        open(&mut h, other);
        assert!(h.has_id("line-0") && !h.has_id("closed"));
    }
}

fn story(id: &str, source: &str) -> Value {
    json!({ "id": id, "title": ["雨"], "title_en": format!("Story {id}"), "level": 1, "source": source,
        "lines": [{ "t": ["雨", "很", "大", "。"], "en": "The rain is heavy." }], "questions": [], "statements": [], "events": [] })
}

#[test]
fn a_story_says_itself_that_it_is_from_a_textbook() {
    let pack = json!({ "version": 1, "stories": [story("a", "original"), story("b", "textbook")] });
    let mut h = Host::with(json!({ "packs": { "stories": "https://host.example/stories.json" } }));
    h.answer(Ok(&pack.to_string()));
    open(&mut h, "b");
    assert!(h.has_id("closed"));
    open(&mut h, "a");
    assert!(h.has_id("line-0"));
}

/// The page marks a text as a textbook text after the learner had begun a card.
#[test]
fn a_card_that_was_begun_is_dropped_when_the_text_is_closed() {
    let mut h = Host::new();
    open(&mut h, "p01");
    h.click_id("line-0");
    h.click_id("pick-0");
    assert_eq!(h.state(), "captured");
    let file = h.export();
    let mut h = Host::with(json!({ "options": { "sources": { "p01": "Textbook" } } }));
    h.import(&file);
    assert_eq!(h.state(), "selecting");
    assert!(h.has_id("closed"));
}

/// The review applet reads the cards from the shared records. Everything it needs to ask and
/// to answer is there, and the card has no review date yet, so it counts as new.
#[test]
fn saved_cards_appear_in_the_review_deck() {
    let mut h = Host::new();
    open(&mut h, "p01");
    h.click_id("line-2");
    let id = at(&h, "車站");
    h.click_id(&id);
    h.click("Save the card");
    assert!(h.shows("Saved") && h.shows("Spaced recall card"));
    let file: Value = serde_json::from_str(&h.export()).unwrap();
    let deck: Vec<OwnCard> = serde_json::from_value(file["data"]["shared-cards"].clone()).unwrap();
    assert_eq!(deck.len(), 1);
    let c = &deck[0];
    assert_eq!((c.kind.as_str(), c.w.as_str(), c.en.as_str()), ("sentence", "車站", "station (bus or train)"));
    assert_eq!(parse_zhuyin(&c.zy).unwrap().len(), 2);
    assert!(review::card(&h.store(), &c.id, Recall::Meaning).is_none());
    // Rating it there gives it a date under its own id.
    assert_eq!(Recall::read(&Recall::Meaning.key(&c.id)), Some((c.id.as_str(), Recall::Meaning)));
    h.reload();
    assert_eq!(cards(&h), deck, "the deck outlives the page");
}

#[test]
fn the_card_can_be_edited_before_it_is_saved() {
    let mut h = Host::new();
    open(&mut h, "p01");
    h.click_id("line-2");
    let id = at(&h, "車站");
    h.click_id(&id);
    h.type_into("Meaning", "");
    assert!(h.shows("Write what the word means in English."));
    assert!(!h.controls().contains(&"Save the card".to_string()));
    h.type_into("Meaning", "bus station");
    h.type_into("Reading", "chē");
    assert!(h.shows("one syllable for each character"));
    h.reload();
    h.type_into("Reading", "chē zhàn");
    h.type_into("The sentence in English", "I noticed it at the station.");
    h.click("Save the card");
    let c = &cards(&h)[0];
    assert_eq!((c.en.as_str(), c.zy.as_str(), c.py.as_str()), ("bus station", "ㄔㄜ ㄓㄢˋ", "chē zhàn"));
    assert_eq!(c.sentence_en.as_deref(), Some("I noticed it at the station."));
}

/// Words that the dictionary does not have are cut into characters, and joined again here.
#[test]
fn a_word_that_was_cut_in_pieces_can_be_joined() {
    let mut h = Host::new();
    h.click("Paste your own text");
    let text = own(&h);
    h.type_into("Chinese text", &text);
    h.click("Use this text");
    open(&mut h, "p01");
    h.click_id("line-0");
    h.click_id("pick-0");
    let t = h.app().sentence().unwrap().t.clone();
    h.click_id("longer");
    assert_eq!(h.app().word(), format!("{}{}", t[0].w, t[1].w));
    h.click_id("shorter");
    assert_eq!(h.app().word(), t[0].w);
    assert!(!h.has_id("shorter"));
}

#[test]
fn a_pasted_text_gives_cards_with_its_own_title() {
    let mut h = Host::new();
    h.click("Paste your own text");
    let text = own(&h);
    h.type_into("Chinese text", &text);
    h.type_into("Title or source", "My notes");
    h.click("Use this text");
    assert_eq!(h.app().text().unwrap().lines.len(), 2);
    h.click_id("line-1");
    h.click_id("pick-0");
    h.click("Save the card");
    let c = &cards(&h)[0];
    assert_eq!((c.w.as_str(), c.source.as_deref(), c.sentence_en.clone()), ("雨", Some("My notes"), None));
    for (bad, why) in [("\u{9a6c}", "Simplified"), ("abc", "no Chinese")] {
        h.click("All texts");
        h.click("Paste your own text");
        h.type_into("Chinese text", bad);
        h.click("Use this text");
        assert!(h.text_in("problem").contains(why));
    }
}

#[test]
fn the_same_word_and_sentence_is_one_card() {
    let mut h = Host::new();
    for en in ["first", "second"] {
        open(&mut h, "p01");
        h.click_id("line-2");
        let id = at(&h, "車站");
        h.click_id(&id);
        assert_eq!(h.shows("You have this card already"), en == "second");
        h.type_into("Meaning", en);
        h.click("Save the card");
    }
    assert_eq!(cards(&h).iter().map(|c| c.en.as_str()).collect::<Vec<_>>(), ["second"]);
}

#[test]
fn the_list_deletes_a_card_and_leaves_photo_cards_alone() {
    let mut h = Host::new();
    h.store().put_card(OwnCard { id: "photo-1".into(), kind: "photo".into(), w: "傘".into(), ..OwnCard::default() });
    open(&mut h, "p01");
    h.click_id("line-0");
    h.click_id("pick-0");
    h.click("Save the card");
    assert!(h.shows("Your cards: 1") && !h.shows("傘"));
    let before = cards(&h);
    h.click_id("delete-0");
    assert_eq!(cards(&h).len(), 1);
    assert!(h.shows("You have no cards yet"));
    h.click("Put it back");
    assert_eq!(cards(&h).len(), before.len());
    h.click_id("delete-0");
    h.click_id("next");
    assert_eq!(h.state(), "idle");
    assert_eq!(cards(&h).iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["photo-1"]);
}

/// The sentence that sounds is marked in the text.
#[test]
fn the_text_follows_the_audio() {
    let mut h = Host::new();
    open(&mut h, "p01");
    h.key(" ");
    h.wait(4000.0);
    let t = h.view();
    let now: Vec<_> = all(&t).into_iter().filter(|(_, e)| e.class.split(' ').any(|c| c == "now")).map(|(_, e)| e.get("id")).collect();
    assert_eq!(now, [Some("line-1")]);
}
