use a009_picture_word_card::*;
use ts_kit::host::{TestHost, all, root, shared_checks};
use ts_kit::packs::{Picture, PicturePack};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn pack() -> PicturePack {
    serde_json::from_str(&std::fs::read_to_string(root().join("packs/pictures.json")).unwrap()).unwrap()
}
/// Every drawing on the screen.
fn drawn(h: &Host) -> Vec<String> {
    all(&h.view()).iter().filter_map(|(_, e)| e.markup.as_ref().map(|m| m.to_string())).collect()
}

/// Turns every card. The second and the fifth word are not known at first. The waits leave
/// the browser's voice time to begin.
fn play(h: &mut Host) {
    h.click("With the picture");
    h.click("Start");
    let mut n = 0;
    while h.state() != "done" {
        h.settle(3000.0);
        h.wait(900.0);
        if n == 1 {
            h.key(" ");
            h.settle(3000.0);
            h.click_id("face");
        } else if n % 2 == 0 {
            h.key("Enter");
        } else {
            h.click_id("turn");
        }
        h.wait(400.0);
        match n {
            1 => h.click_id("no"),
            4 => h.key("1"),
            n if n % 2 == 0 => h.key("2"),
            _ => h.click_id("yes"),
        }
        n += 1;
    }
    h.wait(300.0);
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn every_state_is_reached() {
    let mut h = Host::new();
    assert_eq!(h.state(), "idle");
    play(&mut h);
    for s in ["card", "flipped", "done"] {
        assert!(h.steps.iter().any(|x| x.state == s), "{s}");
    }
    assert_eq!(h.completes().len(), 1);
    assert_eq!((&h.completes()[0]["words"], &h.completes()[0]["knownAtFirst"]), (&json!(8), &json!(6)));
    assert!(h.shows("You knew 6 of 8 words at first"));
}

/// Goes through the whole list, and gives every abstract and function word a drawing in the
/// pack to show that the tag decides.
#[test]
fn words_tagged_abstract_or_function_never_get_an_image() {
    let list = Host::new().env().words.clone();
    let mut p = pack();
    for (i, w) in list.iter().filter(|w| !w.has_tag("concrete")).enumerate() {
        let one = Picture { w: Some(w.w.clone()), alt: "A test drawing.".into(), svg: "<svg viewBox=\"0 0 1 1\"></svg>".into() };
        p.pictures.insert(format!("test-{i}"), one);
    }
    let mut h = TestHost::<App>::with(json!({ "options": { "rounds": 1000 }, "packs": { "pictures": p } }));
    for w in &list {
        let has = h.app().picture(w).is_some();
        if w.has_tag("abstract") || w.has_tag("function") || !w.has_tag("concrete") {
            assert!(!has, "{} has a picture", w.w);
        }
    }
    for w in ["就", "才"] {
        let w = list.iter().find(|x| x.w == w).expect("the list has this word");
        assert!(w.has_tag("function") && h.app().picture(w).is_none());
    }
    // The same on the screen: every card that can come up.
    h.click("Start");
    let cards = h.app().run.ids.len();
    assert!(cards > 35, "{cards}");
    while h.state() != "done" {
        let w = h.app().word(&h.env()).unwrap().clone();
        assert!(w.has_tag("concrete") && !w.has_tag("abstract") && !w.has_tag("function"), "{}", w.w);
        h.key("Enter");
        h.key("2");
    }
    assert_eq!(h.results().len(), cards);
}

#[test]
fn only_images_from_the_picture_pack_load() {
    let p = pack();
    for x in p.pictures.values() {
        for part in ["http:", "https:", "href", "url(", "<image", "<script", "<foreignObject"] {
            assert!(!x.svg.contains(part), "{part} in the drawing: {}", x.alt);
        }
    }
    let mut h = Host::with(json!({ "options": { "rounds": 1000 } }));
    h.click("Start");
    while h.state() != "done" {
        let w = h.app().word(&h.env()).unwrap().clone();
        let own = &p.pictures.values().find(|x| x.w.as_deref() == Some(&w.w)).unwrap().svg;
        assert_eq!(drawn(&h), std::slice::from_ref(own));
        h.key("Enter");
        assert_eq!(drawn(&h), [own.clone(), own.clone()]);
        assert!(all(&h.view()).iter().all(|(_, e)| !matches!(e.tag, "img" | "iframe" | "a" | "input")), "no other image and no search");
        h.key("2");
    }
    assert!(h.network.is_empty());
}

#[test]
fn the_caution_is_in_the_notes_and_only_concrete_nouns_have_pictures() {
    assert!(App::META.note.contains("Caution") && App::META.note.contains("only for things that can be seen"));
    let mut h = Host::new();
    h.click("How to play");
    assert!(h.all_text().contains(App::META.note));
    let env = h.env();
    let with: Vec<&Word> = env.words.iter().filter(|w| h.app().picture(w).is_some()).collect();
    assert!(with.len() > 35);
    assert!(with.iter().all(|w| w.has_tag("concrete") && w.pos == "noun"));
}

#[test]
fn the_word_is_not_in_the_page_before_the_card_is_turned() {
    let mut h = Host::with(json!({ "options": { "rounds": 1000 } }));
    h.click("Start");
    while h.state() != "done" {
        let w = h.app().word(&h.env()).unwrap().clone();
        let all_of = |h: &Host| format!("{}{}", h.all_text(), h.controls().join(" "));
        assert!(!all_of(&h).contains(&w.w), "{}", w.w);
        h.key("Enter");
        assert!(h.text().contains(&w.w) && h.text().contains(&w.en));
        h.key("2");
    }
}

#[test]
fn one_result_for_each_card_and_a_missed_word_comes_back_once() {
    let mut h = Host::new();
    h.click("Start");
    let first = h.app().run.id().to_string();
    let mut turns = 0;
    while h.state() != "done" {
        let missed = h.app().run.id() == first;
        h.key("Enter");
        assert_eq!(h.results().len(), turns, "turning the card is not scored");
        h.key(if missed { "1" } else { "2" });
        turns += 1;
        assert_eq!(h.results().len(), turns);
        assert_eq!(h.last().correct, Some(!missed));
        assert_eq!(h.last().skill(), Some(Skill::Recognise), "the word was heard first");
    }
    assert_eq!(turns, ROUND + 1);
    assert_eq!(h.results().iter().filter(|r| r.item_id == first).count(), 2);
    assert!(!h.sfx.contains(&Sfx::Wrong));
}

#[test]
fn the_word_is_played_at_once_or_only_when_asked() {
    let mut h = Host::new();
    h.click("Start");
    assert_eq!(h.played.len(), 1);
    let mut h = Host::new();
    h.click("When you press Play");
    h.click("Start");
    assert_eq!(h.played.len(), 0);
    h.key("Enter");
    assert_eq!(h.played.len(), 1, "it is heard with the characters");
    h.key("2");
    assert_eq!(h.last().skill(), Some(Skill::Recall));
    h.click("Play the word");
    h.click("Turn the card");
    h.key("2");
    assert_eq!(h.last().skill(), Some(Skill::Recognise));
}

#[test]
fn a_list_without_words_that_can_be_seen_says_so() {
    let h = Host::with(json!({ "vocab": { "version": 1, "source": "student", "items": [
        { "id": "a", "hanzi": "就", "zhuyin": "ㄐㄧㄡˋ", "gloss": "then", "tags": ["function"] }
    ]}}));
    assert_eq!(h.state(), "error");
    assert!(h.text().contains("tagged \"concrete\""));
}

#[test]
fn a_reload_keeps_the_card_and_its_side() {
    let mut h = Host::new();
    h.click("Start");
    h.key("Enter");
    h.key("1");
    h.key("Enter");
    let id = h.app().run.id().to_string();
    h.reload();
    assert_eq!((h.state(), h.app().run.id()), ("flipped", id.as_str()));
}
