use a015_minimal_pair_listen::pairs::{Pair, kind};
use a015_minimal_pair_listen::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::packs::SoundPack;
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn answer(h: &mut Host, right: bool) {
    let a = h.app().trial().answer;
    h.click_id(&format!("opt-{}", if right { a } else { 1 - a }));
}

/// Plays rounds until every pair has come up. `told` looks at the screen after each answer.
fn every_pair(h: &mut Host, right: bool, mut told: impl FnMut(&mut Host, &Pair)) {
    let mut left: BTreeSet<String> = h.app().pairs.iter().map(|p| p.id.clone()).collect();
    h.click("Start");
    for _ in 0..40 {
        for _ in 0..h.app().run.ids.len() {
            let p = h.app().pair().clone();
            answer(h, right);
            told(h, &p);
            left.remove(&p.id);
            h.click_id("next");
        }
        if left.is_empty() {
            return;
        }
        h.click("Practise again");
    }
    panic!("these pairs never came up: {left:?}");
}

/// Answers with keys and with the cards; every fourth answer is wrong.
fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        h.settle(3000.0);
        if n == 1 {
            h.key(" ");
            h.settle(3000.0);
            h.click("Play slowly");
            h.settle(3000.0);
        }
        if n % 4 == 2 {
            answer(h, false);
            h.key("b");
            h.wait(400.0);
            h.settle(4000.0);
            h.click("Play the word");
            h.settle(3000.0);
            h.click_id("next");
            continue;
        }
        let a = h.app().trial().answer;
        h.key(&(a + 1).to_string());
        h.settle(1000.0);
        h.key("Enter");
    }
    h.settle(3000.0);
    let names: Vec<String> = h.controls().into_iter().filter(|c| c.starts_with("Play ")).collect();
    h.click(&names[0]);
    h.settle(4000.0);
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

/// Goes through every pair of the pack.
#[test]
fn each_pair_differs_only_in_tone_or_in_initial() {
    let h = Host::new();
    for p in &h.app().pairs {
        let [a, b] = &p.of;
        assert_eq!(a.syl.len(), b.syl.len(), "{}", p.id);
        let count = |f: &dyn Fn(&Syl, &Syl) -> bool| a.syl.iter().zip(&b.syl).filter(|(x, y)| f(x, y)).count();
        assert_eq!(count(&|x, y| x.final_() != y.final_()), 0, "{}: the rest of the syllable is the same", p.id);
        let (initials, tones) = (count(&|x, y| x.initial() != y.initial()), count(&|x, y| x.tone != y.tone));
        if p.contrast == "tone" {
            assert!(initials == 0 && tones > 0, "{}", p.id);
        } else {
            // 十 and 四 differ in both. The pair is asked for by name, and its note says so.
            let both = p.id == "shi2-si4";
            assert!(initials == 1 && (tones == 0 || both), "{}", p.id);
            assert!(!both || p.note.as_ref().unwrap().contains("also differ in tone"));
        }
        assert!(!a.en.is_empty() && !b.en.is_empty());
    }
    for (a, b) in [("買", "賣"), ("十", "四")] {
        assert!(h.app().pairs.iter().any(|p| p.of[0].w == a && p.of[1].w == b), "{a} and {b}");
    }
    // Only pairs that differ in the end of the syllable are left out.
    let pack: SoundPack = h.env().pack("sounds").unwrap();
    for p in &pack.minimal {
        assert_eq!(h.app().pairs.iter().any(|x| x.id == p.id), p.contrast != "-n / -ng", "{}", p.id);
    }
}

/// Goes through every retroflex pair, after a right and after a wrong answer.
#[test]
fn retroflex_pairs_carry_the_note_about_taiwan() {
    for right in [true, false] {
        let mut h = Host::new();
        let mut seen = 0;
        every_pair(&mut h, right, |h, p| {
            let retroflex = ["zh / z", "ch / c", "sh / s"].contains(&p.contrast.as_str());
            if retroflex {
                let note = p.note.as_ref().expect("every retroflex pair has a note");
                assert!(note.contains("speakers in Taiwan merge"), "{note}");
                assert!(h.text().contains(note), "{}: {}", p.id, h.text());
                seen += 1;
            } else {
                assert!(!h.text().contains("speakers in Taiwan merge"));
            }
        });
        assert!(seen >= 14);
    }
}

#[test]
fn results_group_by_contrast_type() {
    let mut h = Host::new();
    h.click("Start");
    let mut want: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for n in 0..h.app().run.ids.len() {
        let of = want.entry(h.app().pair().contrast.clone()).or_default();
        let right = n % 3 != 0;
        of.0 += usize::from(right);
        of.1 += 1;
        answer(&mut h, right);
        h.key("Enter");
    }
    assert_eq!(h.state(), "done");
    let text = h.text_in("by-kind");
    assert_eq!(want.keys().collect::<Vec<_>>(), ["ch / c", "f / h", "n / l", "sh / s", "tone", "zh / z"]);
    assert_eq!(text.lines().count(), want.len());
    for (k, (right, n)) in want {
        assert_eq!(n, 2);
        let line = format!("{}{right} of {n}", kind(&k));
        assert!(text.lines().any(|l| l == line), "{line:?} is not in {text:?}");
        assert_eq!(h.completes()[0]["contrasts"][&k], json!({ "right": right, "items": n }));
    }
}

#[test]
fn both_words_are_played_one_after_the_other() {
    let mut h = Host::new();
    every_pair(&mut h, true, |h, p| {
        h.click("Hear both words");
        let t = h.app().trial().clone();
        let said = h.played.last().unwrap();
        assert_eq!(said.clips.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), [&p.of[t.left].w, &p.of[1 - t.left].w]);
        // The card of the word that sounds rises: first the left one, then the right one.
        let up = |h: &Host| {
            let v = h.view();
            let card = |i: usize| ts_kit::host::all(&v).iter().any(|(_, e)| e.get("id") == Some(&format!("opt-{i}")) && rises(e));
            [card(0), card(1)]
        };
        h.wait(10.0);
        assert_eq!(up(h), [true, false]);
        h.wait(350.0 + 280.0 * p.of[0].syl.len() as f64);
        assert_eq!(up(h), [false, true]);
        h.settle(3000.0);
        assert_eq!(up(h), [false, false]);
    });
}

fn rises<M>(e: &El<M>) -> bool {
    e.class.split(' ').any(|c| c == "sounds") || e.kids.iter().filter_map(Node::el).any(rises)
}

#[test]
fn the_word_that_is_played_is_the_right_answer() {
    let mut h = Host::new();
    h.click("Start");
    let (mut sides, mut words) = (BTreeSet::new(), BTreeSet::new());
    for _ in 0..12 {
        let t = h.app().trial().clone();
        let w = h.played.last().unwrap().clips[0].text.clone();
        let names = h.controls();
        let card = names.iter().position(|c| c.starts_with(&format!("{w}, "))).unwrap();
        let first = names.iter().position(|c| h.app().pair().of.iter().any(|s| *c == format!("{}, {}", s.w, s.en))).unwrap();
        assert_eq!(card - first, t.answer);
        sides.insert(t.answer);
        words.insert((t.left + t.answer) % 2);
        // Before the answer nothing says which word it was.
        assert!(!h.text().contains("is different"));
        answer(&mut h, true);
        assert_eq!(h.last().detail.as_ref().unwrap()["word"], w);
        h.key("Enter");
    }
    assert_eq!((sides.len(), words.len()), (2, 2), "the answer is not always in the same place");
}

#[test]
fn mistakes_name_the_contrast() {
    let mut h = Host::new();
    every_pair(&mut h, false, |h, p| {
        let r = h.last();
        assert_eq!(r.correct, Some(false));
        let (e, s) = if p.contrast == "tone" { (ErrorType::Tone, Skill::Tone) } else { (ErrorType::Syllable, Skill::Listen) };
        assert_eq!((r.error_type, r.skill()), (Some(e), Some(s)));
        assert_eq!(r.note("contrast"), Some(p.contrast.as_str()));
        assert_ne!(r.note("chosen"), r.note("expected"));
    });
}

#[test]
fn pairs_that_went_badly_come_back() {
    let mut h = Host::new();
    h.click("Start");
    let mut missed = BTreeSet::new();
    for n in 0..12 {
        if n % 2 == 0 {
            missed.insert((h.app().pair().contrast.clone(), h.app().pair().id.clone()));
        }
        answer(&mut h, n % 2 == 1);
        h.key("Enter");
    }
    h.key("Enter");
    let now: BTreeSet<String> = h.app().trials.iter().map(|t| t.pair.clone()).collect();
    for (kind, _) in &missed {
        let back = missed.iter().filter(|(k, id)| k == kind && now.contains(id)).count();
        assert_eq!(back, 1, "one pair of {kind} comes back, and the other one is new");
    }
}

#[test]
fn a_reload_keeps_the_question() {
    let mut h = Host::new();
    h.click("Start");
    answer(&mut h, true);
    h.key("Enter");
    let before = h.app().trials.clone();
    h.reload();
    assert_eq!((h.app().trials.clone(), h.app().run.at(), h.state()), (before, 1, "choosing"));
    h.click("Play the word");
    assert_eq!(h.state(), "playing");
}
