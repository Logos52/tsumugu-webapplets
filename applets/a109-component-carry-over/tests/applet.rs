use a109_component_carry_over::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::pad::full;
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn quiz(h: &Host) -> &Quiz {
    h.app().quiz.as_ref().unwrap()
}
fn write_one(h: &mut Host) {
    let (g, i) = (quiz(h).glyph.clone(), quiz(h).next());
    let pts: Vec<[f32; 2]> = g.median(i).iter().map(|p| full().apply(*p)).collect();
    h.draw("pad", &pts);
}
fn write_component(h: &mut Host) {
    for _ in quiz(h).next()..quiz(h).glyph.count() {
        write_one(h);
    }
}
fn wrong(h: &mut Host) {
    h.draw("pad", &[[20.0, 1000.0], [60.0, 1004.0], [110.0, 996.0]]);
}
fn finish(h: &mut Host) {
    while h.state() != "complete" {
        write_component(h);
    }
}

fn play(h: &mut Host) {
    h.click("Start");
    for n in 0..h.app().run.ids.len() {
        h.settle(3000.0);
        if n == 1 {
            write_component(h);
            wrong(h);
            wrong(h);
            h.wait(1500.0);
        }
        finish(h);
        h.wait(300.0);
        h.key("Enter");
    }
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn a_component_is_traced_once_and_written_three_times() {
    let mut h = Host::new();
    h.click("Start");
    let f = h.app().item().clone();
    assert_eq!((h.state(), f.of.len()), ("tracing", PLACES));
    assert_eq!(quiz(&h).glyph.count(), f.strokes);
    for step in 1..=PLACES {
        write_component(&mut h);
        assert_eq!((h.state(), h.app().step), ("writing", step));
        assert_eq!(h.app().here(), f.of[step - 1]);
        assert_eq!(quiz(&h).glyph.count(), f.strokes);
        assert!(h.results().is_empty());
        assert!(!h.text().contains(&f.of[step - 1]), "{} is on the screen", f.of[step - 1]);
    }
    write_component(&mut h);
    assert_eq!((h.state(), h.last().correct), ("complete", Some(true)));
    for c in &f.of {
        assert!(h.all_text().contains(c.as_str()));
    }
}

#[test]
fn a_slip_in_one_character_counts_for_the_whole() {
    let mut h = Host::new();
    h.click("Start");
    write_component(&mut h);
    wrong(&mut h);
    assert_eq!(h.state(), "mistake");
    finish(&mut h);
    let r = h.last().clone();
    assert_eq!((r.correct, h.app().run.marks[0]), (Some(true), Mark::Half));
    assert_eq!(r.detail.as_ref().unwrap()["mistakes"], json!(1));
}

fn shape(g: &Glyph, strokes: &[usize]) -> Vec<[[f32; 2]; 2]> {
    let all: Vec<[f32; 2]> = strokes.iter().flat_map(|i| g.median(*i).to_vec()).collect();
    let (lo, hi) =
        all.iter().fold(([f32::MAX; 2], [f32::MIN; 2]), |(a, b), p| ([a[0].min(p[0]), a[1].min(p[1])], [b[0].max(p[0]), b[1].max(p[1])]));
    let at = |p: &[f32; 2]| [(p[0] - lo[0]) / (hi[0] - lo[0]).max(1.0), (p[1] - lo[1]) / (hi[1] - lo[1]).max(1.0)];
    strokes.iter().map(|i| [at(&g.median(*i)[0]), at(g.median(*i).last().unwrap())]).collect()
}

#[test]
fn a_component_is_written_the_same_way_in_every_character_of_its_family() {
    let env = Host::new();
    let words = |lesson: u8| Host::with(json!({ "options": { "lesson": lesson } }));
    let mut hosts = vec![env];
    hosts.extend((1..=15).map(words));
    let mut looked = BTreeSet::new();
    let mut glyphs: BTreeMap<String, Rc<Glyph>> = BTreeMap::new();
    let mut odd = vec![];
    for h in &hosts {
        let all = h.app().families(&h.env());
        assert!(all.len() >= 20, "{}", all.len());
        for (f, _) in all {
            let mut shapes = vec![];
            for c in &f.of {
                let g = glyphs.entry(c.clone()).or_insert_with(|| ts_kit::pad::from_files(c).unwrap()).clone();
                let own = &g.make.components.iter().find(|p| p.name == f.name).unwrap().strokes;
                assert_eq!(own.len(), f.strokes, "{} in {c}", f.name);
                shapes.push((c.clone(), shape(&g, own)));
            }
            let far = |a: &[[[f32; 2]; 2]], b: &[[[f32; 2]; 2]]| {
                let ends = a.iter().flatten().zip(b.iter().flatten());
                ends.map(|(p, q)| ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt()).fold(0.0, f32::max)
            };
            let middle = shapes.iter().map(|(_, s)| {
                let mut d: Vec<f32> = shapes.iter().map(|(_, o)| far(s, o)).collect();
                d.sort_by(f32::total_cmp);
                d[d.len() / 2]
            });
            let at = middle.enumerate().min_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0;
            for (c, s) in &shapes {
                if far(&shapes[at].1, s) > 0.5 && looked.insert((f.name.clone(), c.clone())) {
                    odd.push(format!("{} in {c} {:.2}", f.name, far(&shapes[at].1, s)));
                }
            }
        }
    }
    assert!(odd.is_empty(), "{odd:?}");
}
