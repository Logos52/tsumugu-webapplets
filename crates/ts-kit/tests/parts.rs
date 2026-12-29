use ts_core::host::TestHost;
use ts_ink::grid::GridKind;
use ts_kit::columns::Side;
use ts_kit::pad::{Did, Under};
use ts_kit::paste::Own;
use ts_kit::prelude::*;
use ts_kit::texts::{self, Source};
use ts_kit::typed::Look;

struct Parts {
    which: String,
    tiles: Tiles,
    sorting: Sorting,
    gaps: Gaps,
    cols: Columns,
    typed: Typed,
    quiz: Quiz,
    player: Player,
    did: Vec<Did>,
    open: bool,
}

#[derive(Clone, Debug)]
enum Msg {
    Tiles(TilesMsg),
    Into(usize),
    Gaps(GapsMsg),
    Cols(ColumnsMsg),
    Typed(TypedMsg),
    Pad(PadMsg),
    Player(PlayerMsg),
    Check,
}

const WORDS: [&str; 4] = ["我", "喜歡", "喝", "茶"];

impl Applet for Parts {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 0,
        slug: "parts",
        title: "Parts",
        how: "Try them.",
        packs: &["strokes", "sentences"],
        states: &["idle"],
        keys: &[],
        note: "",
    };

    fn init(cx: &mut Cx<Msg>, _: Option<Value>) -> Result<Self, Fault> {
        let which: String = cx.env.option("part", "tiles".to_string());
        let g = Glyphs::new(&cx.env)?.get("人").ok_or_else(|| Fault::pack("strokes", "人 is missing"))?;
        Ok(Parts {
            tiles: if which == "list" { Tiles::list(vec![2, 0, 3, 1]) } else { Tiles::bank(vec![2, 0, 3, 1]) },
            which,
            sorting: Sorting::new(
                vec!["People".into(), "Drinks".into()],
                WORDS.iter().enumerate().map(|(i, w)| (w.to_string(), i % 2)).collect(),
                cx.now,
            ),
            gaps: Gaps::new(2, vec![0, 1, 2]),
            cols: Columns::new(vec![0, 1, 2], vec![2, 0, 1]),
            typed: Typed::default(),
            player: Player::new(g.clone()),
            quiz: Quiz::new(g, 1.0),
            did: vec![],
            open: true,
        })
    }
    fn update(&mut self, m: Msg, cx: &mut Cx<Msg>) {
        match m {
            Msg::Tiles(m) => self.tiles.update(m, cx),
            Msg::Into(g) => {
                self.sorting.put(g, cx);
                if self.sorting.goes_on() {
                    self.sorting.go_on(cx);
                }
            }
            Msg::Gaps(m) => self.gaps.update(m, cx),
            Msg::Cols(m) => {
                self.cols.update(m, cx);
            }
            Msg::Typed(m) => self.typed.update(m),
            Msg::Pad(m) => self.did.extend(self.quiz.update(m, cx)),
            Msg::Player(m) => self.player.update(m, cx.now),
            Msg::Check => self.open = false,
        }
    }
    fn view(&self, vx: &Vx) -> Node<Msg> {
        let face =
            |i: usize| Face::word(vx, &Tok { w: WORDS[i].into(), ..Tok::default() }).mark((!self.open).then_some(i.is_multiple_of(2)));
        let body = match self.which.as_str() {
            "tiles" => self.tiles.view(self.open, "Tap the words in order", face, Msg::Tiles),
            "list" => self.tiles.list_view(self.open, face, Msg::Tiles),
            "sorting" => {
                let group = |name: &'static str| Group { name: name.into(), head: text(name) };
                let face = |id: &str, _| span().zh().text(id.to_string());
                return self.sorting.view("Where does it go?", face, vec![group("People"), group("Drinks")], Msg::Into, empty());
            }
            "gaps" => div()
                .kid(self.gaps.gap(0, "Gap 1", self.open, face, Msg::Gaps))
                .kid(self.gaps.gap(1, "Gap 2", self.open, face, Msg::Gaps))
                .kid(self.gaps.bank_view(self.open, face, Msg::Gaps)),
            "columns" => self.cols.view(
                self.open,
                ("Words", "Meanings"),
                |left, i| Side {
                    name: if left { WORDS[i].into() } else { format!("meaning {i}").into() },
                    node: if left { span().zh().text(WORDS[i]) } else { text(format!("meaning {i}")) },
                    mark: (!self.open).then_some(self.cols.partner(left, i) == Some(i)),
                },
                Msg::Cols,
            ),
            "player" => self.player.bar(Msg::Player),
            "typed" => self.typed.view(vx, Look::new("Type the reading").zh().keys().off(!self.open), Msg::Typed),
            _ => self.quiz.view(
                vx,
                self.open,
                "Write 人",
                &Under { grid: GridKind::Mi, arrow: true, numbers: true, model: 0.4, ..Under::default() },
                Msg::Pad,
            ),
        };
        let play = div().class("play").kid(div().class("scene").kid(body));
        play.kid(div().class("dock").kid(btn("Check").class("go").id("check").hotkey("Enter").disabled(!self.open).on_click(Msg::Check)))
    }
    fn state(&self) -> &'static str {
        "idle"
    }
    fn save(&self) -> Value {
        Value::Null
    }
    fn animating(&self) -> bool {
        self.quiz.animating()
    }
    fn tick(&mut self, cx: &mut Cx<Msg>) {
        self.quiz.tick(cx.now);
    }
}

fn host(part: &str) -> TestHost<Parts> {
    TestHost::with(json!({ "options": { "part": part } }))
}

#[test]
fn space_plays_while_the_slider_of_the_strokes_has_the_focus() {
    let mut h = host("player");
    h.focus("player-place");
    h.key(" ");
    assert!(h.app().player.playing);
    h.key(" ");
    assert!(!h.app().player.playing);
}

#[test]
fn a_carried_tile_goes_before_the_tile_that_is_pressed() {
    for (tile, before, row) in [("2", "3", [0, 2, 3, 1]), ("2", "1", [0, 3, 2, 1]), ("1", "0", [2, 1, 0, 3])] {
        let mut h = host("list");
        assert_eq!(h.app().tiles.row, [2, 0, 3, 1]);
        h.click_id(&format!("tile-{tile}"));
        h.click_id(&format!("tile-{before}"));
        assert_eq!(h.app().tiles.row, row, "{tile} before {before}");
    }
}

#[test]
fn a_number_of_another_question_changes_nothing() {
    let mut h = host("list");
    h.msg(Msg::Tiles(TilesMsg::Put(7, 0)));
    assert_eq!(h.app().tiles.row, [2, 0, 3, 1]);
    let mut h = host("tiles");
    h.msg(Msg::Tiles(TilesMsg::Tap(7)));
    assert!(h.app().tiles.row.is_empty());
    let mut h = host("gaps");
    h.msg(Msg::Gaps(GapsMsg::Put(0, 7)));
    h.msg(Msg::Gaps(GapsMsg::Word(7)));
    assert_eq!(h.app().gaps.fill, [None, None]);
    let mut h = host("columns");
    h.msg(Msg::Cols(ColumnsMsg::Join(0, 7)));
    assert!(h.app().cols.pairs.is_empty());
    let mut h = host("sorting");
    h.msg(Msg::Into(7));
    assert!(h.app().sorting.run.marks.is_empty());
}

#[test]
fn picking_up_is_silent_when_sounds_are_off() {
    let mut h = host("list");
    h.focus("tile-2");
    h.key(" ");
    assert_eq!(h.sfx.len(), 1);
    h.key("Escape");
    h.engine.shell.prefs.sound = false;
    h.key(" ");
    assert_eq!(h.sfx.len(), 1, "no sound while sounds are off");
}

#[test]
fn tiles_by_tap_drag_and_keyboard() {
    let mut h = host("tiles");

    h.click_id("tile-0");
    h.click_id("tile-1");
    assert_eq!(h.app().tiles.row, [0, 1]);
    h.drag("2", "row", 1);
    assert_eq!(h.app().tiles.row, [0, 2, 1]);
    h.drag("2", "bank", 0);
    assert_eq!(h.app().tiles.row, [0, 1]);

    h.key("1");
    h.key("3");
    assert_eq!(h.app().tiles.row, [0, 1, 2, 3]);
    h.key("Backspace");
    assert_eq!(h.app().tiles.row, [0, 1, 2]);

    h.focus("tile-2");
    h.key("ArrowLeft");
    h.key("ArrowLeft");
    assert_eq!(h.app().tiles.row, [2, 0, 1]);
    assert_eq!(h.focused(), Some("tile-2"));

    h.carry("3", "row", 1);
    assert_eq!(h.app().tiles.row, [2, 3, 0, 1]);
    h.carry("3", "bank", 9);
    assert_eq!(h.app().tiles.row, [2, 0, 1]);
    h.key("Enter");
    assert!(!h.app().open, "Enter checks the answer when no control takes it");
}

#[test]
fn a_list_is_rearranged() {
    let mut h = host("list");
    assert_eq!(h.app().tiles.row, [2, 0, 3, 1]);
    h.drag("1", "row", 0);
    assert_eq!(h.app().tiles.row, [1, 2, 0, 3]);
    h.focus("tile-3");
    h.key("ArrowUp");
    h.key("ArrowUp");
    h.key("ArrowUp");
    h.key("ArrowUp");
    assert_eq!(h.app().tiles.row, [3, 1, 2, 0]);

    h.click_id("tile-0");
    h.click_id("tile-1");
    assert_eq!(h.app().tiles.row, [3, 0, 1, 2]);
    h.carry("3", "row", 9);
    assert_eq!(h.app().tiles.row, [0, 1, 2, 3]);
}

#[test]
fn a_card_goes_into_its_group_and_a_wrong_one_waits_for_the_reason() {
    let mut h = host("sorting");
    h.key("1");
    assert_eq!((h.app().sorting.run.at(), h.app().sorting.last()), (1, Some(WORDS[0])));
    h.drag(WORDS[1], "group-1", 0);
    assert_eq!(h.app().sorting.run.at(), 2);
    h.click_id("group-1");
    let s = &h.app().sorting;
    assert_eq!((s.run.told(), s.chosen, s.group(), s.last()), (Some(Mark::Wrong), Some(1), 0, None));
    h.msg(Msg::Into(0));
    assert_eq!(h.app().sorting.run.marks.len(), 3, "the card is answered");
    assert_eq!(h.app().sorting.missed(), [(WORDS[2].to_string(), 0)]);
}

#[test]
fn gaps_fill_in_turn() {
    let mut h = host("gaps");
    h.key("2");
    assert_eq!((h.app().gaps.fill.clone(), h.app().gaps.active), (vec![Some(1), None], 1));
    h.drag("0", "gap-1", 0);
    assert!(h.app().gaps.is_full());
    h.click_id("gap-0");
    assert_eq!(h.app().gaps.fill, [None, Some(0)]);
    h.drag("0", "gap-0", 0);
    assert_eq!(h.app().gaps.fill, [Some(0), None], "a word is only in one gap");
    h.carry("2", "gap-1", 0);
    assert_eq!(h.app().gaps.fill, [Some(0), Some(2)]);
    h.click("Check");
    h.check_screen();
}

#[test]
fn a_used_gap_word_cannot_be_placed_again() {
    let mut h = host("gaps");
    h.key("1");
    assert_eq!(h.app().gaps.fill, [Some(0), None]);
    assert!(h.app().gaps.used(0));
    h.key("1");
    assert_eq!(h.app().gaps.fill.iter().filter(|slot| **slot == Some(0)).count(), 1);
    assert_eq!(h.app().gaps.fill, [Some(0), None]);
}

#[test]
fn columns_join_from_either_side() {
    let mut h = host("columns");
    h.click_id("left-0");
    h.click_id("right-2");
    h.click_id("right-1");
    h.click_id("left-1");
    assert_eq!(h.app().cols.pairs, [(0, 2), (1, 1)]);
    h.drag("right-0", "left-0", 0);
    h.drag("left-2", "right-2", 0);
    assert!(h.app().cols.all_joined());
    assert_eq!(h.app().cols.partner(false, 0), Some(0));
    h.click("Check");
    h.check_screen();
}

#[test]
fn typed_with_the_zhuyin_keys() {
    let mut h = host("typed");
    h.click("Show Zhuyin keys");
    for k in ["ㄏ", "ㄜ"] {
        h.click(k);
    }
    h.click("first tone, space bar");
    assert_eq!(h.app().typed.text.trim(), "ㄏㄜ");
    h.type_into("Type the reading", "he1");
    assert_eq!(h.app().typed.text, "he1");
}

fn stroke(h: &TestHost<Parts>, i: usize) -> Vec<[f32; 2]> {
    h.app().quiz.glyph.median(i).iter().map(|p| ts_kit::pad::full().apply(*p)).collect()
}

#[test]
fn a_character_is_written_and_checked() {
    let mut h = host("quiz");
    let (a, b) = (stroke(&h, 0), stroke(&h, 1));
    h.draw("pad", &b);
    assert!(matches!(&h.app().did[..], [Did::Wrong { stroke: 0, .. }]), "the second stroke comes too early: {:?}", h.app().did);
    assert_eq!(h.app().quiz.now.wrong.len(), 1);
    h.draw("pad", &a);
    h.draw("pad", &b);
    assert!(h.app().quiz.done());
    assert_eq!(h.app().quiz.clean(), 1);
    assert_eq!(h.app().quiz.mistakes(), 1);
    h.wait(1500.0);
    assert!(!h.app().quiz.animating());
}

#[test]
fn a_character_is_written_with_the_keyboard() {
    let mut h = host("quiz");
    for i in 0..2 {
        let pts = ts_ink::geom::simplify(&stroke(&h, i), 24.0);
        h.focus("check");
        h.focus("pad");
        let mut pen = [512.0f32, 512.0];
        for (n, p) in pts.iter().enumerate() {
            for (axis, less, more) in [(0, "ArrowLeft", "ArrowRight"), (1, "ArrowUp", "ArrowDown")] {
                while (p[axis] - pen[axis]).abs() > 16.0 {
                    let up = p[axis] > pen[axis];
                    h.key(if up { more } else { less });
                    pen[axis] += if up { 32.0 } else { -32.0 };
                }
            }
            assert_eq!(h.attr("pad", "data-pen"), Some(format!("{},{}", pen[0], pen[1])));
            h.key(if n + 1 == pts.len() { "Enter" } else { " " });
        }
    }
    assert!(h.app().quiz.done(), "{:?}", h.app().did);
    assert!(h.app().open, "Enter ended the strokes and did not press Check");
}

#[test]
fn after_three_misses_the_stroke_is_shown() {
    let mut h = host("quiz");
    for _ in 0..3 {
        h.draw("pad", &[[100.0, 900.0], [300.0, 900.0]]);
    }
    assert_eq!(h.app().quiz.helped(), 1);
    assert!(h.said().contains("Showing stroke 1"), "{}", h.said());
}

#[test]
fn a_recording_keeps_the_number_of_its_line() {
    let env = host("tiles").env();
    let mut all = texts::passages(&env).unwrap();
    assert!(all.len() >= 10 && all.windows(2).all(|w| w[0].level <= w[1].level));
    let numbers = |t: &texts::Text, from| t.clips(&env, Voice::default(), from).into_iter().map(|c| c.0).collect::<Vec<_>>();
    for t in &mut all {
        assert!(t.source == Source::Original && t.words().count() > 5, "{}", t.id);
        assert_eq!(numbers(t, 0), (0..t.lines.len()).collect::<Vec<_>>(), "{}", t.id);
        t.lines[0].audio.clear();
        assert_eq!(numbers(t, 0), (1..t.lines.len()).collect::<Vec<_>>(), "{}", t.id);
    }
}

#[test]
fn a_pasted_text_is_read_like_a_passage() {
    let env = host("tiles").env();
    let own = Own::new("Mine", "我喜歡喝茶。你呢？OK");
    let text = own.read(&env);
    let words: Vec<&str> = text.words().collect();
    assert_eq!(words, ["我", "喜歡", "喝", "茶", "你", "呢"]);
    assert_eq!((text.lines.len(), text.places("喝"), text.clips(&env, Voice::default(), 0).len()), (2, vec![(0, 2)], 0));
    assert_eq!(text.facts(), "Your own text, 6 words");
    let mut notes = texts::Notes::new();
    notes.insert("我".into(), WordNote { status: Some(Status::Known), ..WordNote::default() });
    assert_eq!((text.tally(&notes).known, text.tally(&notes).all()), (1, 6));
}

#[test]
fn reviews_have_their_own_dates() {
    use std::rc::Rc;
    use ts_core::store::Memory;
    let store = Store::new(Rc::new(Memory::default()), "guest", "parts");
    let now = 1.8e12;
    let by = review::Scheduler::default();
    let first = |what: Recall, r: Rating| {
        let c = by.next(&review::card(&store, "桌子", what).unwrap_or_default(), r, now, 0);
        store.set_review(&what.key("桌子"), c);
        c
    };
    let meaning = first(Recall::Meaning, Rating::Easy);
    let write = first(Recall::Write, Rating::Again);
    assert!(meaning.due > now + 86_400_000.0 && write.due < now + 120_000.0);
    assert_eq!(review::due(&store, now), []);
    assert_eq!(review::due(&store, now + 120_000.0), [("桌子".to_string(), Recall::Write)]);
    assert_eq!(review::due(&store, now + 4e10).len(), 2);
    assert_eq!(review::wait(&write, now), "1 min");
}

#[test]
fn the_components_of_every_character_can_be_read() {
    let folder = ts_kit::host::root().join("packs");
    let read = |name: &str| std::fs::read_to_string(folder.join(name)).unwrap();
    let own: ts_kit::packs::StrokePack = serde_json::from_str(&read("strokes.json")).unwrap();
    let all: BTreeMap<String, String> = serde_json::from_str(&read("strokes/parts.json")).unwrap();
    assert!(all.len() > 1900);
    for (c, of) in &all {
        let data = own.get(c).cloned().unwrap_or_else(|| {
            let code = c.chars().next().unwrap() as u32;
            serde_json::from_str(&read(&format!("strokes/{code:x}.json"))).unwrap()
        });
        let g = Glyph::made(c, data, Some(of)).unwrap();
        assert!(g.make.many(), "{c}: {of}");
        for i in 0..g.make.components.len() {
            let (own, fit) = g.piece(i).unwrap();
            assert_eq!(own.count(), g.make.components[i].strokes.len(), "{c}");
            assert!((1.0..=1.75).contains(&fit.scale));
        }
    }
}
