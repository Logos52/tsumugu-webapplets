use a003_successive_relearning::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;
use ts_kit::sched::session::Outcome;

type Host = TestHost<App>;
const DAY: f64 = 86_400_000.0;
const FIELD: &str = "Zhuyin, or pinyin with tones";

fn top(h: &Host) -> Word {
    h.env().word(h.app().top()).unwrap().clone()
}
/// Pinyin with tone numbers, as a learner types it.
fn numbers(s: &[Syl]) -> String {
    s.iter().map(Syl::pinyin_number).collect()
}
fn answer(h: &mut Host, text: &str) {
    h.type_into(FIELD, text);
    h.key("Enter");
}
fn right(h: &mut Host) {
    let t = numbers(&top(h).syl);
    answer(h, &t);
}
/// The right syllables, with a wrong tone on the first. Tone 4 is never the spoken form of tone 3.
fn wrong(h: &mut Host) {
    let mut s = top(h).syl;
    s[0].tone = if s[0].tone == 4 { 1 } else { 4 };
    answer(h, &numbers(&s));
}

fn play(h: &mut Host) {
    h.click("Three times");
    h.click("Once");
    h.click("Start");
    h.click("Check");
    // Typed text that cannot be checked is no mistake.
    answer(h, "hello");
    let mut n = 0;
    while h.state() != "done" {
        match n {
            0 => {
                h.click("Show zhuyin keys");
                h.click("Hide zhuyin keys");
                let t = top(h).zy;
                h.type_into(FIELD, &t);
                h.click("Check");
            }
            1 | 4 => wrong(h),
            6 => answer(h, "ma3"),
            _ => right(h),
        }
        h.wait(1200.0);
        if n == 1 {
            h.click("Play the word");
            h.wait(1200.0);
        }
        h.key("Enter");
        n += 1;
    }
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn three_right_answers_and_a_session_that_is_stopped() {
    let mut h = Host::new();
    h.click("Three times");
    h.click("Start");
    for n in 0..8 {
        if n == 2 {
            wrong(&mut h)
        } else {
            right(&mut h)
        }
        h.wait(1200.0);
        h.click("Next");
    }
    h.click("Stop here");
    h.keep("play-three-times");
    assert_eq!(h.state(), "done");
}

#[test]
fn a_missed_word_comes_back_until_it_was_right_once_or_three_times() {
    for target in [1, 3] {
        let mut h = Host::with(json!({ "options": { "target": target } }));
        h.click("Start");
        let mut seen: BTreeMap<String, (u32, u32)> = BTreeMap::new();
        let mut n = 0;
        while h.state() != "done" {
            let w = top(&h).w;
            let e = seen.entry(w.clone()).or_default();
            assert!(e.0 < target, "{w} was finished and came again");
            if n % 3 == 0 && e.1 < 2 {
                e.1 += 1;
                wrong(&mut h);
                assert_eq!(h.state(), "requeued");
                assert!(h.app().queue().contains(&w));
            } else {
                e.0 += 1;
                let last = e.0 == target;
                right(&mut h);
                assert_eq!(h.state(), if last { "criterion-met" } else { "answered" });
            }
            h.key("Enter");
            assert_eq!(h.app().queue().contains(&w), seen[&w].0 < target);
            n += 1;
        }
        assert!(seen.values().all(|x| x.0 == target), "{seen:?}");
        assert!(seen.values().any(|x| x.1 > 0));
        assert_eq!(h.results().len(), n, "one result for each answer");
    }
}

#[test]
fn a_missed_word_goes_back_under_two_others() {
    let mut h = Host::new();
    h.click("Start");
    let before = h.app().queue();
    wrong(&mut h);
    assert!(h.text().contains("comes after 2 other words"), "{}", h.text());
    h.key("Enter");
    let after = h.app().queue();
    assert_eq!(after[..4], [&before[1], &before[2], &before[0], &before[3]].map(String::clone));
}

/// Also for words that another applet has put on the schedule with steps of a few minutes.
#[test]
fn a_finished_word_is_due_at_least_one_day_ahead() {
    for (state, misses) in
        [(None, 0), (None, 1), (None, 2), (Some("learning"), 0), (Some("learning"), 1), (Some("review"), 0), (Some("review"), 1)]
    {
        let mut h = Host::new();
        if let Some(s) = state {
            for w in &h.env().words {
                let c = json!({ "state": s, "due": h.now - 5.0, "last": h.now - DAY, "stability": 0.4, "difficulty": 7.0, "reps": 2 });
                h.store().set_review(&Recall::Sound.key(&w.w), serde_json::from_value(c).unwrap());
            }
        }
        h.click("Start");
        let words = h.app().words.clone();
        while h.state() != "done" {
            let w = top(&h).w;
            if h.app().counts(&w).1 < misses {
                wrong(&mut h)
            } else {
                right(&mut h)
            }
            if h.state() == "criterion-met" {
                let c = review::card(&h.store(), &w, Recall::Sound).unwrap();
                assert!(c.due >= h.now + DAY, "{w}, {state:?}, {misses} misses: {} days", (c.due - h.now) / DAY);
                assert!(h.text().contains("You see it again in"));
            }
            h.key("Enter");
        }
        assert_eq!(words.len(), 8);
    }
}

#[test]
fn stopping_is_logged_and_the_open_words_come_first_next_time() {
    let mut h = Host::new();
    h.click("Start");
    right(&mut h);
    h.key("Enter");
    wrong(&mut h);
    h.key("Enter");
    let open: BTreeSet<String> = h.app().queue().into_iter().collect();
    assert_eq!(open.len(), 7);
    h.click("Stop here");
    assert_eq!(h.state(), "done");
    let c = &h.completes()[0];
    assert_eq!((&c["stopped"], &c["finished"], &c["unfinished"].as_array().unwrap().len()), (&json!(true), &json!(1), &7));
    assert!(h.text().contains("These come first next time"));
    h.days_later(1.0);
    h.click("Practise again");
    let first: BTreeSet<String> = h.app().words[..7].iter().cloned().collect();
    assert_eq!(first, open);
    // They are not forgotten when the next session is too short for all of them.
    h.click("Stop here");
    h.click("Three times");
    h.click("Practise again");
    while h.state() != "done" {
        right(&mut h);
        h.key("Enter");
    }
    assert_eq!(h.app().left.len(), 3);
    // The whole session was finished, and that is logged too.
    assert_eq!(h.completes().last().unwrap()["stopped"], json!(false));
}

/// Every word of the list: both scripts are right, the reading is not shown before the
/// answer, and a wrong tone is called a wrong tone.
#[test]
fn every_word_can_be_typed_in_zhuyin_and_in_pinyin() {
    let h = Host::new();
    for w in &h.env().words {
        for t in [w.zy.clone(), w.py.clone(), numbers(&w.syl), w.py.replace(' ', "")] {
            let got = read(&t, &w.syl).unwrap_or_else(|e| panic!("{} {t}: {e}", w.w)).1;
            assert!(got.len() == w.syl.len() && got.iter().zip(&w.syl).all(|(a, b)| a.same_sound(b)), "{} {t}: {got:?}", w.w);
        }
    }
    let all: Vec<Word> = h.env().words.clone();
    for part in all.chunks(8) {
        let items: Vec<Value> = part.iter().map(|w| json!({ "id": w.id, "hanzi": w.w, "zhuyin": w.zy, "gloss": w.en })).collect();
        let mut h = Host::with(json!({ "vocab": { "version": 1, "source": "student", "items": items } }));
        h.click("Start");
        for _ in part {
            let w = top(&h);
            assert!(h.shows(&w.w) && h.shows(&w.en));
            assert!(!h.text().contains(&w.py), "{}", w.w);
            wrong(&mut h);
            assert_eq!((h.last().correct, h.last().error_type), (Some(false), Some(ErrorType::Tone)), "{}", w.w);
            h.key("Enter");
            right_until_gone(&mut h, &w.w);
        }
        assert_eq!(h.state(), "done");
    }
}
fn right_until_gone(h: &mut Host, w: &str) {
    while h.state() != "done" && h.app().queue().iter().any(|x| x == w) && h.app().top() != w && h.app().counts(h.app().top()).1 > 0 {
        right(h);
        h.key("Enter");
    }
    while h.state() != "done" && h.app().counts(h.app().top()).1 > 0 {
        right(h);
        h.key("Enter");
    }
}

/// The keys on the screen alone are enough. Where they are depends on the width of the applet,
/// so they are not part of the recorded steps.
#[test]
fn the_zhuyin_keys_on_the_screen_can_give_every_answer() {
    let mut h = Host::new();
    h.click("Start");
    h.click("Show zhuyin keys");
    while h.state() != "done" {
        for s in top(&h).syl {
            let (letters, tone) = s.zhuyin_parts();
            for c in letters.chars().chain(tone) {
                h.click_id(&format!("key-{:x}", c as u32));
            }
            if tone.is_none() {
                h.click_id("key-first");
            }
        }
        h.click("Check");
        assert_eq!(h.last().correct, Some(true), "{}", h.text());
        h.key("Enter");
    }
}

#[test]
fn text_that_is_no_reading_is_not_a_mistake() {
    let mut h = Host::with(json!({ "vocab": { "version": 1, "source": "student", "items": [
        { "id": "a", "hanzi": "老虎", "zhuyin": "ㄌㄠˇ ㄏㄨˇ", "gloss": "tiger" }
    ]}}));
    h.click("Start");
    for (t, says) in
        [(" ", "Type how the word sounds"), ("老虎", "not the characters"), ("laohu", "Add the tones"), ("hello", "Check the spelling")]
    {
        answer(&mut h, t);
        assert_eq!((h.state(), h.results().len()), ("prompt", 0));
        assert!(h.text().contains(says), "{t}: {}", h.text());
    }
    // Two third tones: the first one is spoken as a second tone.
    answer(&mut h, "lao2hu3");
    assert_eq!(h.app().told.as_ref().unwrap().outcome, Outcome::Met);
    assert!(h.text().contains("as they are spoken. Word lists write lǎo hǔ"), "{}", h.text());
}

#[test]
fn a_reload_keeps_the_pile_and_the_answer() {
    let mut h = Host::new();
    h.click("Start");
    wrong(&mut h);
    let (q, told) = (h.app().queue(), h.app().told.clone());
    h.reload();
    assert_eq!((h.app().queue(), h.app().told.clone(), h.state()), (q, told, "requeued"));
    h.click("Next");
    h.type_into(FIELD, "ma");
    h.reload();
    assert_eq!(h.app().typed.text, "ma");
}
