use serde_json::json;
use ts_core::host::TestHost;
use ts_core::prelude::*;
use ts_kit::run::{Mark, Run, Stage};

struct Round {
    run: Run,
}

impl Applet for Round {
    type Msg = u8;
    const META: Meta = Meta {
        no: 0,
        slug: "round",
        title: "Round",
        how: "Answer.",
        packs: &[],
        states: &["idle", "ask", "told", "done", "error"],
        note: "",
    };

    fn init(_: &mut Cx<u8>, _: Option<Value>) -> Result<Self, Fault> {
        Ok(Round { run: Run::start(vec!["a".into(), "b".into()], 0.0) })
    }

    fn update(&mut self, msg: u8, cx: &mut Cx<u8>) {
        match msg {
            1 => {
                self.run.judge(cx, Mark::Right, "go");
            }
            _ => {
                self.run.next(cx, json!({}));
            }
        }
    }

    fn view(&self, _: &Vx) -> Node<u8> {
        div().text(self.run.id().to_string())
    }

    fn state(&self) -> &'static str {
        match self.run.stage {
            Stage::Idle => "idle",
            Stage::Ask => "ask",
            Stage::Told => "told",
            Stage::Done => "done",
        }
    }

    fn save(&self) -> Value {
        json!({ "stage": self.state() })
    }
}

#[test]
fn a_second_next_after_the_round_does_not_complete_again() {
    let mut host = TestHost::<Round>::new();
    host.strict = false;
    host.msg(1);
    host.msg(0);
    host.msg(1);
    host.msg(0);
    assert_eq!(host.completes().len(), 1);
    host.msg(0);
    assert_eq!(host.completes().len(), 1);
    assert_eq!(host.app().run.stage, Stage::Done);
}
