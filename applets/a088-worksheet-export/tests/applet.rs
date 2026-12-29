use a088_worksheet_export::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::ink::sheet::{Mark, Shade};
use ts_kit::paper::{Kind, Look, One};
use ts_kit::prelude::*;

type Host = TestHost<App>;

fn play(h: &mut Host) {
    h.type_into("Your own characters", "永寫");
    h.click_id("none");
    h.click_id("c-永");
    h.click_id("c-寫");
    h.click("Nine");
    h.click("Large");
    h.click("Every square");
    h.click("3");
    h.click_id("print");
}

#[test]
fn shared() {
    shared_checks::<App>(play);
}

#[test]
fn a_sheet_is_printed_as_it_is_shown() {
    let mut h = Host::new();
    let list = h.app().chosen(&h.env());
    assert_eq!(list.len(), 8);
    h.click_id("print");
    assert_eq!((h.state(), h.completes().len(), h.printed.len()), ("printed", 1, 1));
    let pages = h.printed[0].clone();
    assert!(pages.len() > 1 && pages.iter().all(|p| p.starts_with("<svg ") && p.contains("210 297")));
    h.click_id("none");
    assert!(h.attr("print", "disabled").is_some());
}

#[test]
fn a_window_that_cannot_print_says_so() {
    let mut h = Host::new();
    h.can_print = false;
    h.click_id("print");
    assert!(h.text().contains("This window cannot print."));
    assert_eq!((h.state(), h.completes().len()), ("idle", 0));
}

#[test]
fn own_characters_come_first_and_only_once() {
    let mut h = Host::new();
    let known = h.app().list[0].c.clone();
    h.click_id("none");
    h.type_into("Your own characters", &format!("永a{known}永"));
    let now: Vec<String> = h.app().chosen(&h.env()).into_iter().map(|t| t.c).collect();
    assert_eq!(now, ["永".to_string(), known.clone()]);
    assert_eq!(h.app().picked.all(&h.env(), &h.app().list).iter().filter(|t| t.c == known).count(), 1);
    h.type_into("Your own characters", "");
    assert!(!h.app().chosen(&h.env()).iter().any(|t| t.c == "永"));
    h.type_into("Your own characters", "国");
    assert!(h.text().contains("Traditional"));
}

#[test]
fn the_gray_fades_and_stops() {
    let p = Practice::default();
    let all: Vec<Option<Shade>> = (0..20).map(|i| p.shade(i, 20)).collect();
    assert_eq!(all[0], Some(Shade::Ink));
    let order = [Some(Shade::Soft), Some(Shade::Trace), Some(Shade::Pale), None];
    assert!(all[1..].windows(2).all(|w| order.iter().position(|o| *o == w[0]) <= order.iter().position(|o| *o == w[1])));
    assert!(order.iter().all(|o| all[1..].contains(o)));
    assert!(all.iter().filter(|s| s.is_none()).count() >= 8);
    let one = Practice { model: Model::One, rows: 1 };
    assert!((1..10).all(|i| one.shade(i, 10).is_none()));
}

#[test]
fn every_square_lies_on_the_paper() {
    let h = Host::new();
    let env = h.env();
    let of: Vec<One> = h.app().chosen(&env).into_iter().map(|t| One::from_files(&env, t)).collect();
    for size in [ts_kit::paper::Size::Large, ts_kit::paper::Size::Medium, ts_kit::paper::Size::Small] {
        let look = Look { size, ..Look::PLAIN };
        let wide = look.paper.room().0;
        for row in Practice::default().rows(&of, &look) {
            for m in &row.marks {
                if let Mark::Grid { at, cell, .. } = m {
                    assert!(at[0] >= 0.0 && at[0] + cell <= wide + 0.05 && *cell <= row.h + 0.01);
                }
            }
        }
    }
}

#[test]
fn the_pages_can_be_leafed_through_before_printing() {
    let mut h = Host::new();
    h.click("All");
    assert!(h.text().contains("Page 1 of"), "{}", h.text());
    assert!(h.attr("back", "disabled").is_some());
    h.click_id("next");
    assert!(h.text().contains("Page 2 of"));
    h.click_id("none");
    h.click_id(&format!("c-{}", h.app().list[0].c));
    assert!(!h.text().contains("Page 2 of"));
}
