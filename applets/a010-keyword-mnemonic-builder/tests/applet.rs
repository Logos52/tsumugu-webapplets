use a010_keyword_mnemonic_builder::{alike::alike, *};
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

/// Another applet, which knows nothing of this one and only shows a word.
struct Other(String);

impl Applet for Other {
    type Msg = ();
    const META: Meta = Meta { no: 8, slug: "other", title: "Other", how: "", packs: &[], states: &["idle", "error"], note: "" };
    fn init(cx: &mut Cx<()>, _: Option<Value>) -> Result<Self, Fault> {
        Ok(Other(cx.env.option("word", "茶".to_string())))
    }
    fn update(&mut self, (): (), _: &mut Cx<()>) {}
    fn view(&self, vx: &Vx) -> Node<()> {
        zh::line(&[Tok::new(&self.0)]).view(vx)
    }
    fn state(&self) -> &'static str {
        "idle"
    }
    fn save(&self) -> Value {
        Value::Null
    }
}

fn open(h: &mut Host, word: &str) {
    h.click("Pick a word");
    h.wait(200.0);
    h.type_into("Find a word", word);
    h.wait(100.0);
    h.key("Enter");
    h.settle(3000.0);
}

/// Tries to save nothing, then builds three memory aids, changes one and removes one.
fn play(h: &mut Host) {
    h.click("Pick a word");
    h.wait(200.0);
    h.click("Show more words");
    h.wait(100.0);
    h.click_id("word-12");
    h.settle(3000.0);
    h.click("Play the word");
    h.settle(3000.0);
    h.click("Save");
    h.wait(300.0);
    h.click_id("like-1");
    h.wait(300.0);
    h.click("Save");
    h.wait(300.0);
    h.type_into("Picture or story", "I see both of them in front of my house.");
    h.wait(100.0);
    h.click("Save");
    h.wait(300.0);
    h.key("Enter");
    h.wait(200.0);
    h.type_into("Find a word", "table");
    h.wait(100.0);
    h.key("Enter");
    h.settle(3000.0);
    h.type_into("Keyword", "jaw");
    h.wait(100.0);
    h.type_into("Picture or story", "My jaw hits the edge of the table.");
    h.wait(100.0);
    h.click("Save");
    h.wait(300.0);
    h.click("Change it");
    h.settle(3000.0);
    h.type_into("Picture or story", "I fall, and my jaw hits the edge of the table.");
    h.wait(100.0);
    h.click("Save");
    h.wait(300.0);
    h.click_id("edit-0");
    h.settle(3000.0);
    h.click("Remove");
    h.wait(100.0);
    h.click("Press again to remove");
    h.wait(100.0);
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
    for s in ["editing", "error", "saved", "idle"] {
        assert!(h.steps.iter().any(|x| x.state == s), "{s}");
    }
    assert_eq!(h.results().len(), 3);
    assert_eq!(h.completes().len(), 3);
    assert_eq!(h.store().words().len(), 1, "one was removed");
    assert!(h.shows("Your memory aids") && h.shows("I fall, and my jaw hits the edge of the table."));
}

#[test]
fn a_saved_mnemonic_shows_on_the_words_card_in_other_applets() {
    let mut h = Host::new();
    open(&mut h, "茶");
    h.type_into("Keyword", "chart");
    h.type_into("Picture or story", "Tea runs over a chart.");
    h.click("Save");
    // Here.
    h.tap_word("茶");
    assert!(h.all_text().matches("Tea runs over a chart.").count() == 2);
    // In another applet with the records of the same learner.
    let mut o = TestHost::<Other>::new();
    o.tap_word("茶");
    assert!(!o.all_text().contains("chart"));
    o.import(&h.export());
    o.tap_word("茶");
    let card = o.text_in("ts-card");
    assert!(card.contains("Your memory aid") && card.contains("chart") && card.contains("Tea runs over a chart."), "{card}");
}

#[test]
fn saving_an_empty_mnemonic_is_blocked_with_a_message() {
    let mut h = Host::new();
    open(&mut h, "茶");
    for (keyword, story, says) in
        [("", "", "nothing to save"), ("  ", " \n ", "nothing to save"), ("chart", "  ", "The picture is missing")]
    {
        h.type_into("Keyword", keyword);
        h.type_into("Picture or story", story);
        assert_eq!(h.state(), "editing");
        h.click("Save");
        assert_eq!(h.state(), "error");
        assert!(h.shows("Not saved") && h.shows(says), "{}", h.text());
        assert!(h.store().words().is_empty() && h.results().is_empty() && h.completes().is_empty());
    }
    assert_eq!(h.focused(), Some("story"));
    h.type_into("Picture or story", "Tea runs over a chart.");
    assert_eq!(h.state(), "editing", "the message goes away");
    h.click("Save");
    assert_eq!(h.state(), "saved");
}

#[test]
fn mnemonics_are_stored_locally_and_are_in_the_payload_and_the_export() {
    let mut h = Host::new();
    open(&mut h, "桌子");
    h.type_into("Keyword", " jaw ");
    h.type_into("Picture or story", "My jaw hits the table.");
    h.click("Save");
    let note = h.store().word("桌子");
    assert_eq!((note.keyword.as_deref(), note.mnemonic.as_deref()), (Some("jaw"), Some("My jaw hits the table.")));
    let r = h.last();
    assert_eq!((r.note("word"), r.note("keyword"), r.note("story")), (Some("桌子"), Some("jaw"), Some("My jaw hits the table.")));
    assert_eq!((r.correct, r.error_type), (None, None));
    assert_eq!(h.results().len(), 1);
    let file: Value = serde_json::from_str(&h.export()).unwrap();
    assert_eq!(file["data"]["shared-words"]["桌子"], json!({ "keyword": "jaw", "mnemonic": "My jaw hits the table." }));
    assert!(h.network.is_empty());
    h.reload();
    assert_eq!(h.store().word("桌子"), note);
    assert!(h.shows("My jaw hits the table."));
}

#[test]
fn a_story_of_the_parts_needs_no_keyword() {
    let mut h = Host::new();
    open(&mut h, "休息");
    assert!(h.shows("A tree. A person beside a tree is resting."));
    h.wait(300.0);
    h.type_into("Picture or story", "A person rests beside a tree.");
    h.wait(100.0);
    h.click("Save");
    assert_eq!(h.store().word("休息").keyword, None);
    assert_eq!(h.last().note("keyword"), Some(""));
    h.wait(300.0);
    h.tap_word("休息");
    h.wait(300.0);
    assert!(h.text_in("ts-card").contains("A person rests beside a tree."));
    h.keep("play-parts");
}

/// Every word of the list gets at least one suggestion for every syllable, and every word
/// opens without a fault on the screen.
#[test]
fn every_word_has_suggestions_for_its_sound() {
    let mut h = Host::new();
    let words = h.env().words.clone();
    let pack: ts_kit::packs::ComponentPack = h.env().pack("components").unwrap();
    let parts: Vec<&str> =
        pack.parts.iter().map(|p| p.c.as_str()).chain(pack.chars.iter().flat_map(|c| c.parts.iter().map(|p| p.c.as_str()))).collect();
    for w in &words {
        for s in &w.syl {
            assert!(!alike(&s.base).is_empty(), "{} in {}", s.base, w.w);
        }
        h.msg(Msg::Open(w.w.clone()));
        // The check takes 气 in 氣, 尔 in 你 and 网 for Simplified characters. Here they are parts
        // of Traditional ones, and the pack lists them as parts.
        let part = |b: &String| parts.iter().any(|p| *b == format!("Simplified characters on the screen: ['{p}']"));
        let bad: Vec<String> = h.audit().into_iter().filter(|b| !part(b)).collect();
        assert!(bad.is_empty(), "{}: {bad:?}", w.w);
        assert!(h.has_id("like-1") && h.shows(&w.en));
    }
}

#[test]
fn a_suggestion_goes_into_the_keyword_and_out_again() {
    let mut h = Host::new();
    open(&mut h, "電腦");
    h.click("guardian");
    h.click("now");
    assert_eq!(h.app().draft().keyword, "guardian now");
    assert!(h.text_in("join").contains("“guardian now” and “computer”"));
    h.click("guardian");
    assert_eq!(h.app().draft().keyword, "now");
}

#[test]
fn words_are_found_by_meaning_sound_and_characters() {
    let mut h = Host::new();
    h.click("Pick a word");
    for q in ["coffee", "kafei", "kā fēi", "ㄎㄚ", "咖"] {
        h.type_into("Find a word", q);
        assert!(h.controls().iter().any(|c| c == "咖啡, coffee"), "{q}");
    }
    h.type_into("Find a word", "zzz");
    assert!(h.shows("No word in your list fits"));
}

#[test]
fn words_that_went_wrong_are_offered_first() {
    let mut h = Host::new();
    h.other_result("listen-and-pick", Scored::new("x").right(false).word("鑰匙"));
    h.click("Pick a word");
    assert!(h.text_in("word-0").contains("鑰匙"));
}

#[test]
fn what_was_written_and_not_saved_is_kept() {
    let mut h = Host::new();
    open(&mut h, "茶");
    h.type_into("Keyword", "chart");
    h.reload();
    assert_eq!((h.state(), h.app().draft().keyword.as_str()), ("editing", "chart"));
    h.click("Other word");
    h.type_into("Find a word", "水");
    h.click("水, water");
    assert_eq!(h.app().draft(), Draft::default());
    h.click("Other word");
    h.type_into("Find a word", "茶");
    h.click("茶, tea");
    assert_eq!(h.app().draft().keyword, "chart");
}
