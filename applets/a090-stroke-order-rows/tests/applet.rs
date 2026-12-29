use a090_stroke_order_rows::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::ink::sheet::{Mark, Shade};
use ts_kit::paper::{Kind, Look, One};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn play(h: &mut Host) {
    h.type_into("Your own characters", "好國");
    h.click_id("none");
    h.click_id("c-好");
    h.click_id("c-國");
    h.click("Star");
    h.click("Small");
    h.click("2");
    h.click("Letter");
    h.click_id("print");
}

fn one(h: &Host, c: &str) -> One {
    One::from_files(&h.env(), Target { c: c.into(), word: c.into(), place: 0 })
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn a_character_is_built_by_component_and_then_put_together() {
    let h = Host::new();
    let of = [one(&h, "好")];
    let rows = Steps::default().rows(&of, &Look::PLAIN);
    let new: Vec<Vec<usize>> = rows
        .iter()
        .flat_map(|r| &r.marks)
        .filter_map(|m| match m {
            Mark::Strokes { which: Some(w), shade: Shade::Ink, .. } => Some(w.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(new, [vec![0], vec![1], vec![2], vec![0], vec![1], vec![2], vec![0, 1, 2], vec![3, 4, 5]]);
    let said: Vec<&str> = rows
        .iter()
        .flat_map(|r| &r.marks)
        .filter_map(|m| if let Mark::Text { body, .. } = m { Some(body.as_str()) } else { None })
        .collect();
    for name in ["Component 1", "Component 2", "Together"] {
        assert!(said.contains(&name), "{said:?}");
    }
}

#[test]
fn a_box_is_closed_last() {
    let h = Host::new();
    let of = [one(&h, "國")];
    let rows = Steps::default().rows(&of, &Look::PLAIN);
    let last: Vec<_> = rows.iter().rev().find(|r| r.marks.iter().any(|m| matches!(m, Mark::Strokes { .. }))).unwrap().marks.clone();
    let new: Vec<usize> = last
        .iter()
        .filter_map(|m| if let Mark::Strokes { which: Some(w), shade: Shade::Ink, .. } = m { Some(w.len()) } else { None })
        .collect();
    assert_eq!(new, [2, 8, 1]);
}

#[test]
fn every_square_lies_on_the_paper_and_has_an_empty_one_below() {
    let h = Host::new();
    let of: Vec<One> = ["一", "好", "國", "聽", "灣", "體", "寫"].map(|c| one(&h, c)).into();
    for size in [ts_kit::paper::Size::Large, ts_kit::paper::Size::Medium, ts_kit::paper::Size::Small] {
        let look = Look { size, ..Look::PLAIN };
        let wide = look.paper.room().0;
        let rows = Steps { under: 2 }.rows(&of, &look);
        let squares = |r: &ts_kit::ink::sheet::Row| -> Vec<f32> {
            r.marks
                .iter()
                .filter_map(|m| if let Mark::Grid { at, cell, .. } = m { Some(at[0]).filter(|x| x + cell <= wide + 0.05) } else { None })
                .collect()
        };
        let grids = |r: &ts_kit::ink::sheet::Row| r.marks.iter().filter(|m| matches!(m, Mark::Grid { .. })).count();
        assert!(rows.iter().all(|r| squares(r).len() == grids(r)));
        for (i, r) in rows.iter().enumerate().filter(|(_, r)| grids(r) > 0 && r.marks.iter().any(|m| matches!(m, Mark::Strokes { .. }))) {
            assert_eq!(squares(r), squares(&rows[i + 1]));
            assert_eq!(squares(r), squares(&rows[i + 2]));
        }
    }
}
