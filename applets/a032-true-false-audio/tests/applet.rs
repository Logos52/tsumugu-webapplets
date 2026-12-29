use a032_true_false_audio::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn say(h: &mut Host, i: usize, yes: bool) {
    h.click_id(&format!("{}-{i}", if yes { "true" } else { "false" }));
}
fn answer(h: &mut Host, wrong: usize) {
    let ask = h.app().now().0.ask.clone();
    for (i, (_, yes)) in ask.into_iter().enumerate() {
        say(h, i, yes == (i >= wrong));
    }
    h.key("Enter");
}
fn play(h: &mut Host) {
    h.click("Start");
    h.wait(300.0);
    answer(h, 0);
    h.click_id("hear-0");
    h.click_id("next");
    h.click_id("part-1");
    h.click_id("slow");
    say(h, 0, true);
    answer(h, 2);
    h.click_id("next");
    answer(h, 0);
    h.click_id("next");
    h.click_id("missed");
    answer(h, 0);
    h.click_id("next");
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn every_story_has_four_facts_with_a_true_and_a_false_side() {
    let h = Host::new();
    assert_eq!(h.app().all.len(), 10);
    for t in &h.app().all {
        assert!(t.facts.len() >= 4, "{}", t.p.id);
        for (line, yes, no) in t.facts {
            assert!(*line < t.p.lines.len() && yes != no && yes.ends_with('.') && no.ends_with('.'), "{yes} {no}");
        }
    }
}

#[test]
fn a_story_never_has_only_true_or_only_false_sentences() {
    let h = Host::new();
    let mut rng = Rng::new(7);
    for _ in 0..200 {
        let item = h.app().all[3].fresh(&mut rng);
        let yes = item.ask.iter().filter(|a| a.1).count();
        assert!(item.ask.len() == 4 && (1..4).contains(&yes));
    }
}

#[test]
fn nothing_of_the_text_shows_before_the_check() {
    let mut h = Host::new();
    h.click("Start");
    let lines = h.app().now().1.p.lines.clone();
    assert!(lines.iter().all(|l| !h.all_text().contains(&l.en)) && h.app().now().0.tale.speaker.on);
    answer(&mut h, 1);
    assert!(h.shows("3 of 4 are right") && h.shows("You said"), "{}", h.text());
    let line = h.app().now().1.facts[h.app().now().0.ask[0].0].0;
    assert!(h.shows(&lines[line].en));
}

#[test]
fn a_mark_can_be_changed_until_the_check() {
    let mut h = Host::new();
    h.click("Start");
    say(&mut h, 0, true);
    say(&mut h, 0, false);
    assert_eq!(h.app().now().0.said[0], Some(false));
    assert_eq!(h.attr("false-0", "aria-pressed").as_deref(), Some("true"));
}
