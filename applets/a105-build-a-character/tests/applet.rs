use a105_build_a_character::frame::{cells, ink, spots, way};
use a105_build_a_character::*;
use ts_kit::host::{TestHost, all, shared_checks};
use ts_kit::packs::CharInfo;
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn parts(h: &Host) -> Vec<String> {
    h.app().now().1.parts.iter().map(|p| p.c.clone()).collect()
}
fn tile(h: &Host, part: &str) -> usize {
    let item = h.app().now().0;
    (0..item.bank.len()).find(|i| item.bank[*i] == part && !item.gaps.used(*i)).unwrap()
}
fn stranger(h: &Host) -> usize {
    let (item, own) = (h.app().now().0, parts(h));
    (0..item.bank.len()).find(|i| !own.contains(&item.bank[*i]) && !item.gaps.used(*i)).unwrap()
}
fn build(h: &mut Host, order: &[String]) {
    for p in order {
        let i = tile(h, p);
        h.click_id(&format!("word-{i}"));
    }
}
fn answer(h: &mut Host) {
    build(h, &parts(h));
    h.key("Enter");
}
fn only(c: &str) -> Host {
    let file = std::fs::read_to_string(ts_kit::host::root().join("packs/components.json")).unwrap();
    let mut pack: Value = serde_json::from_str(&file).unwrap();
    pack["chars"].as_array_mut().unwrap().retain(|d| d["c"] == c);
    let mut h = Host::with_pack("components", Some(&pack.to_string()));
    h.click("Start");
    h
}

fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        let own = parts(h);
        match n {
            1 => {
                let i = stranger(h);
                h.click_id(&format!("word-{i}"));
                h.click_id(&format!("word-{i}"));
                h.click_id(&format!("word-{i}"));
                build(h, &own[1..]);
                h.click("Check");
            }
            2 => {
                let (a, b) = (tile(h, &own[0]), stranger(h));
                h.drag(&a.to_string(), "place-0", 0);
                h.drag(&b.to_string(), "place-1", 0);
                h.drag(&b.to_string(), "bank", 0);
                build(h, &own[1..]);
                h.key("Enter");
            }
            3 => {
                for p in &own {
                    let i = tile(h, p);
                    h.key(&(i + 1).to_string());
                }
                h.key("Enter");
            }
            4 => {
                build(h, &own.iter().rev().cloned().collect::<Vec<_>>());
                h.key("Enter");
            }
            _ => answer(h),
        }
        h.click_id("next");
    }
    h.click_id("missed");
    while h.state() != "done" {
        answer(h);
        h.key("Enter");
    }
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn every_character_has_one_place_for_each_part_and_six_different_tiles() {
    let h = Host::new();
    assert_eq!(h.app().pack.len(), 170);
    for c in &h.app().pack {
        assert_eq!(spots(way(c)).len(), c.parts.len(), "{}", c.c);
        for at in 0..c.parts.len() {
            let others = h.app().others(c, at);
            assert!(others.len() >= 5, "{} has {} other parts for place {at}", c.c, others.len());
            assert!(others.iter().all(|(_, p)| *p != c.c && c.parts.iter().all(|own| own.c != *p)), "{}", c.c);
        }
    }
}

#[test]
fn the_places_and_the_parts_stay_in_the_frame() {
    let h = Host::new();
    let inside = |a: [f32; 4]| a[0] >= 0.0 && a[1] >= -0.03 && a[2] <= 1.03 && a[3] <= 1.0 && a[2] - a[0] >= 0.3 && a[3] - a[1] >= 0.27;
    let all: Vec<&CharInfo> = h.app().pack.iter().collect();
    let glyphs: BTreeSet<&str> = all.iter().flat_map(|c| c.parts.iter().map(|p| p.c.as_str())).collect();
    for c in all {
        let n = c.parts.len();
        assert!(cells(way(c), &vec![None; n]).into_iter().all(inside), "{}", c.c);
        for g in &glyphs {
            for at in 0..n {
                let mut placed = vec![None; n];
                placed[at] = Some(*g);
                let cells = cells(way(c), &placed);
                assert!(cells.iter().copied().all(inside), "{g} in {}: {cells:?}", c.c);
                let [x0, y0, x1, y1] = ink(way(c), at, g, cells[at]);
                assert!(x1 - x0 > 0.28 && y1 - y0 > 0.28, "{g} in {}", c.c);
            }
        }
    }
}

#[test]
fn the_right_parts_make_the_character_and_every_part_is_explained() {
    let mut h = only("打");
    assert!(h.text().contains("to hit") && h.text().contains("dǎ"), "{}", h.text());
    answer(&mut h);
    assert_eq!((h.last().correct, h.last().error_type, h.state()), (Some(true), None, "told"));
    assert_eq!((h.last().note("word"), h.last().note("chosen")), (Some("打"), Some("扌丁")));
    assert!(h.text_in("frame").contains('打'));
    let t = h.text_in("parts");
    assert!(t.contains("Meaning") && t.contains("A hand, which does the hitting.") && t.contains("Sound"), "{t}");
    assert!(!h.has_id("yours"));
}

#[test]
fn every_stroke_belongs_to_one_part() {
    let h = Host::new();
    let glyphs = Glyphs::new(&h.env()).unwrap();
    let folder = ts_kit::host::root().join("packs/strokes");
    let makes: BTreeMap<String, String> = serde_json::from_str(&std::fs::read_to_string(folder.join("parts.json")).unwrap()).unwrap();
    for c in &h.app().pack {
        let g = glyphs.get(&c.c).unwrap_or_else(|| {
            let file = std::fs::read_to_string(folder.join(format!("{:x}.json", c.c.chars().next().unwrap() as u32))).unwrap();
            Glyph::made(&c.c, serde_json::from_str(&file).unwrap(), makes.get(&c.c).map(String::as_str)).unwrap()
        });
        let g = written::remade(c, g);
        let of = written::of(c, &g).unwrap_or_else(|| panic!("{}: {:?}", c.c, g.make));
        let mut all = of.concat();
        all.sort_unstable();
        assert_eq!(all, (0..g.count()).collect::<Vec<_>>(), "{}", c.c);
    }
}

#[test]
fn after_the_check_the_parts_are_written_one_after_another() {
    let mut h = only("國");
    answer(&mut h);
    let t = h.text_in("parts");
    assert!(t.contains("starts first, closes last") && t.contains("written in between"), "{t}");
    let playing = |h: &Host| h.app().player.as_ref().unwrap().playing;
    assert!(playing(&h));
    h.settle(20_000.0);
    assert!(!playing(&h));
    h.click("Watch again");
    assert!(playing(&h));
    h.click("See the result");
    assert_eq!(h.state(), "done");
    let mut h = only("道");
    answer(&mut h);
    let t = h.text_in("parts");
    assert!(t.contains("written first") && t.contains("written last"), "{t}");
}

#[test]
fn a_wrong_part_and_a_wrong_place_are_told_apart() {
    let mut h = only("打");
    build(&mut h, &["丁".to_string(), "扌".to_string()]);
    h.click("Check");
    assert_eq!((h.last().correct, h.last().error_type), (Some(false), Some(ErrorType::Order)));
    assert!(h.text().contains("Right parts, wrong places"), "{}", h.text());

    let mut h = Host::new();
    h.click("Start");
    let own = parts(&h);
    build(&mut h, &own[1..]);
    assert_eq!(h.app().now().0.gaps.fill[0].map(|i| h.app().now().0.bank[i].clone()), Some(parts(&h)[1].clone()));
    let i = stranger(&h);
    h.click_id(&format!("word-{i}"));
    h.click("Check");
    assert_eq!((h.last().correct, h.last().error_type), (Some(false), Some(ErrorType::Form)));
    assert!(h.has_id("yours"));
}

#[test]
fn a_part_that_is_there_twice_fits_both_ways() {
    let mut h = only("林");
    assert_eq!(h.app().now().0.bank.iter().filter(|p| *p == "木").count(), 2);
    let (a, b) = {
        let bank = &h.app().now().0.bank;
        (bank.iter().position(|p| p == "木").unwrap(), bank.iter().rposition(|p| p == "木").unwrap())
    };
    h.click_id(&format!("word-{b}"));
    h.click_id(&format!("word-{a}"));
    h.click("Check");
    assert_eq!(h.last().correct, Some(true));
}

#[test]
fn a_part_can_be_taken_back_and_its_place_is_the_next_one() {
    let mut h = Host::new();
    h.click("Start");
    let own = parts(&h);
    build(&mut h, &own);
    let first = h.app().now().0.gaps.fill[0].unwrap();
    h.click_id(&format!("word-{first}"));
    assert_eq!((h.app().now().0.gaps.fill[0], h.app().now().0.gaps.active), (None, 0));
    let i = stranger(&h);
    h.click_id(&format!("word-{i}"));
    assert_eq!(h.app().now().0.gaps.fill[0], Some(i));
    h.click_id("place-0");
    assert_eq!(h.app().now().0.gaps.fill[0], None);
    build(&mut h, &own[..1]);
    h.click("Check");
    assert_eq!(h.last().correct, Some(true));
}

#[test]
fn the_character_is_not_on_the_screen_before_the_answer() {
    let mut h = Host::new();
    h.click("Start");
    for _ in 0..h.app().run.ids.len() {
        let c = h.app().now().1.c.clone();
        let tree = h.view();
        let shown: String = all(&tree).iter().flat_map(|(_, e)| e.attrs.iter().map(|(_, v)| v.to_string())).collect();
        assert!(!h.all_text().contains(&c) && !shown.contains(&c), "{c}");
        answer(&mut h);
        h.click_id("next");
    }
}

#[test]
fn a_reload_keeps_the_parts() {
    let mut h = Host::new();
    h.click("Start");
    let own = parts(&h);
    build(&mut h, &own[..1]);
    let before = h.app().items.clone();
    h.reload();
    assert_eq!((h.state(), &h.app().items), ("building", &before));
    let own = parts(&h);
    build(&mut h, &own[1..]);
    h.click("Check");
    let told = h.text_in("parts");
    h.reload();
    assert_eq!((h.state(), h.text_in("parts")), ("told", told));
}

#[test]
fn characters_that_went_badly_come_back() {
    let mut h = Host::new();
    h.click("Start");
    let ids = h.app().run.ids.clone();
    for n in 0..ids.len() {
        if n == 1 {
            let i = stranger(&h);
            h.click_id(&format!("word-{i}"));
            let own = parts(&h);
            build(&mut h, &own[1..]);
            h.key("Enter");
        } else {
            answer(&mut h);
        }
        h.click_id("next");
    }
    h.click("Practice again");
    let next = &h.app().run.ids;
    assert!(next.contains(&ids[1]));
    assert!(ids.iter().enumerate().all(|(n, id)| n == 1 || !next.contains(id)), "the others are new");
}
