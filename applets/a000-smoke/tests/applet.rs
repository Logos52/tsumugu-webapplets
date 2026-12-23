use a000_smoke::App;
use ts_core::host::TestHost;
use ts_core::prelude::*;

#[test]
fn another_applet_sends_a_result() {
    let mut h = TestHost::<App>::new();
    h.other_result("listen-and-pick", Scored::new("茶").right(true).word("茶"));
    assert_eq!(h.state(), "told");
    h.click("Start");
    h.keep("play-told");
}

#[test]
fn play() {
    let mut h = TestHost::<App>::new();
    h.check_screen();
    h.tap_word("在圖書館");
    assert_eq!(h.card().as_deref(), Some("在圖書館"));
    h.key("Escape");
    h.click("Start");
    h.key("4");
    h.type_into("Its sound in zhuyin", "ㄕㄨ");
    h.click("Check");
    h.drag("0", "row", 0);
    h.drag("3", "row", 1);
    h.click("看");
    h.drag("2", "row", 1);
    h.drag("0", "row", 1);
    h.drag("0", "row", 0);
    h.carry("1", "row", 1);
    h.click("Check");
    h.draw("pad", &[[160.0, 300.0], [480.0, 310.0], [860.0, 290.0]]);
    h.draw("pad", &[[500.0, 120.0], [510.0, 520.0], [500.0, 880.0], [420.0, 800.0]]);
    h.click("Check");
    h.click("Play the word");
    h.wait(2500.0);
    assert_eq!(h.state(), "heard");
    h.click("Go on");
    h.wait(1300.0);
    assert_eq!(h.state(), "done");
    let right: Vec<_> = h.results().iter().map(|r| r.correct).collect();
    assert_eq!(right, [Some(true); 3]);
    assert_eq!(h.completes().len(), 1);
    assert!(h.errors().is_empty());
    h.keep("play");
}
