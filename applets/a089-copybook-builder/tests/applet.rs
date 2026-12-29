use a089_copybook_builder::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn play(h: &mut Host) {
    h.type_into("Title", "Night market");
    h.set("Add to the copybook", "p02");
    h.click("Add");
    h.click_id("up-2");
    h.click_id("out-0");
    h.click("Down");
    h.click_id("own");
    h.type_into("Chinese text", "今天天氣很好。我們去公園吧！");
    h.type_into("Title or source", "My day");
    h.click("Add this text");
    h.click("Trace");
    h.click_id("print");
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn a_copybook_holds_words_texts_and_own_texts() {
    let mut h = Host::new();
    assert_eq!(h.app().parts.len(), 2);
    play(&mut h);
    let names: Vec<bool> = h.app().parts.iter().map(|p| matches!(p, Source::Own(_))).collect();
    assert_eq!(names, [false, false, true]);
    assert_eq!((h.state(), h.printed.len(), h.app().way), ("printed", 1, Way::Down));
    let pages = h.printed[0].clone();
    assert!(pages[0].contains("Night market") && pages.concat().contains("My day"));
    for _ in 0..3 {
        h.click_id("out-0");
    }
    assert!(h.attr("print", "disabled").is_some());
    h.reload();
    assert!(h.app().parts.is_empty());
}

#[test]
fn a_line_never_starts_with_a_closing_mark() {
    let piece = |c: char| Piece { c: c.to_string(), reading: String::new(), glyph: None, punct: "，。「」".contains(c) };
    let all: Vec<Piece> = "他說：「好，我們走。」就走了。".chars().map(piece).collect();
    for n in 3..12 {
        let lines = cut(&all, n);
        assert_eq!(lines.concat().len(), all.len());
        assert!(lines.iter().all(|l| l.len() <= n && !"，。」".contains(l[0].c.as_str())), "{n}");
    }
}

#[test]
fn a_simplified_text_is_not_taken() {
    let mut h = Host::new();
    h.click_id("own");
    h.type_into("Chinese text", "我们去学校。");
    h.click("Add this text");
    assert_eq!(h.app().parts.len(), 2);
    assert!(h.text().contains("Traditional characters"));
}
