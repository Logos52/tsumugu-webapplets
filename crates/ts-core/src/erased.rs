use crate::app::*;
use crate::engine::Root;
use crate::node::Node;
use crate::types::Fault;
use serde_json::Value;
use std::any::Any;
use std::rc::Rc;

pub trait Runs: Sized + 'static {
    type Msg: Clone + 'static;
    fn update(&mut self, msg: Self::Msg, cx: &mut Cx<Self::Msg>);
    fn view(&self, vx: &Vx) -> Node<Root<Self::Msg>>;
    fn state(&self) -> &'static str;
    fn save(&self) -> Value;
    fn animating(&self) -> bool;
    fn tick(&mut self, cx: &mut Cx<Self::Msg>);
    fn store_changed(&mut self, cx: &mut Cx<Self::Msg>);
    fn card(&mut self, what: &CardEvent, cx: &mut Cx<Self::Msg>);
}

impl<A: Applet> Runs for A {
    type Msg = A::Msg;
    fn update(&mut self, msg: A::Msg, cx: &mut Cx<A::Msg>) {
        Applet::update(self, msg, cx);
    }
    fn view(&self, vx: &Vx) -> Node<Root<A::Msg>> {
        Applet::view(self, vx).map(Root::App)
    }
    fn state(&self) -> &'static str {
        Applet::state(self)
    }
    fn save(&self) -> Value {
        Applet::save(self)
    }
    fn animating(&self) -> bool {
        Applet::animating(self)
    }
    fn tick(&mut self, cx: &mut Cx<A::Msg>) {
        Applet::tick(self, cx);
    }
    fn store_changed(&mut self, cx: &mut Cx<A::Msg>) {
        Applet::store_changed(self, cx);
    }
    fn card(&mut self, what: &CardEvent, cx: &mut Cx<A::Msg>) {
        Applet::card(self, what, cx);
    }
}

#[derive(Clone)]
pub struct AnyMsg(Rc<dyn Any>);

impl AnyMsg {
    fn of<M: 'static>(m: M) -> AnyMsg {
        AnyMsg(Rc::new(m))
    }
    fn into<M: Clone + 'static>(self) -> Option<M> {
        self.0.downcast::<M>().ok().map(Rc::unwrap_or_clone)
    }
}

trait Inside {
    fn update(&mut self, msg: AnyMsg, cx: &mut Cx<AnyMsg>);
    fn view(&self, vx: &Vx) -> Node<Root<AnyMsg>>;
    fn state(&self) -> &'static str;
    fn save(&self) -> Value;
    fn animating(&self) -> bool;
    fn tick(&mut self, cx: &mut Cx<AnyMsg>);
    fn store_changed(&mut self, cx: &mut Cx<AnyMsg>);
    fn card(&mut self, what: &CardEvent, cx: &mut Cx<AnyMsg>);
}

struct Of<A>(A);

impl<A: Applet> Inside for Of<A> {
    fn update(&mut self, msg: AnyMsg, cx: &mut Cx<AnyMsg>) {
        if let Some(m) = msg.into() {
            cx.part(AnyMsg::of, |cx| self.0.update(m, cx));
        }
    }
    fn view(&self, vx: &Vx) -> Node<Root<AnyMsg>> {
        self.0.view(vx).map(|m| Root::App(AnyMsg::of(m)))
    }
    fn state(&self) -> &'static str {
        self.0.state()
    }
    fn save(&self) -> Value {
        self.0.save()
    }
    fn animating(&self) -> bool {
        self.0.animating()
    }
    fn tick(&mut self, cx: &mut Cx<AnyMsg>) {
        cx.part(AnyMsg::of, |cx| self.0.tick(cx));
    }
    fn store_changed(&mut self, cx: &mut Cx<AnyMsg>) {
        cx.part(AnyMsg::of, |cx| self.0.store_changed(cx));
    }
    fn card(&mut self, what: &CardEvent, cx: &mut Cx<AnyMsg>) {
        cx.part(AnyMsg::of, |cx| self.0.card(what, cx));
    }
}

pub struct Erased(Box<dyn Inside>);

impl Erased {
    pub fn init<A: Applet>(cx: &mut Cx<AnyMsg>, saved: Option<Value>) -> Result<Erased, Fault> {
        let app = cx.part(AnyMsg::of, |cx| A::init(cx, saved))?;
        Ok(Erased(Box::new(Of(app))))
    }
}

impl Runs for Erased {
    type Msg = AnyMsg;
    fn update(&mut self, msg: AnyMsg, cx: &mut Cx<AnyMsg>) {
        self.0.update(msg, cx);
    }
    fn view(&self, vx: &Vx) -> Node<Root<AnyMsg>> {
        self.0.view(vx)
    }
    fn state(&self) -> &'static str {
        self.0.state()
    }
    fn save(&self) -> Value {
        self.0.save()
    }
    fn animating(&self) -> bool {
        self.0.animating()
    }
    fn tick(&mut self, cx: &mut Cx<AnyMsg>) {
        self.0.tick(cx);
    }
    fn store_changed(&mut self, cx: &mut Cx<AnyMsg>) {
        self.0.store_changed(cx);
    }
    fn card(&mut self, what: &CardEvent, cx: &mut Cx<AnyMsg>) {
        self.0.card(what, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Engine, Out};
    use crate::host::text_of;
    use crate::node::{Event, On, btn, div};
    use crate::store::Memory;
    use serde_json::json;

    struct Count {
        n: i64,
        ticks: i64,
    }

    #[derive(Clone, Debug, PartialEq)]
    enum Msg {
        Add(i64),
        Late,
    }

    impl Applet for Count {
        type Msg = Msg;
        const META: Meta =
            Meta { no: 0, slug: "count", title: "Count", how: "Press.", packs: &[], states: &["idle", "error"], keys: &[], note: "" };
        fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
            cx.after(10.0, Msg::Late);
            Ok(Count { n: saved.and_then(|v| v["n"].as_i64()).unwrap_or(0), ticks: 0 })
        }
        fn update(&mut self, m: Msg, cx: &mut Cx<Msg>) {
            match m {
                Msg::Add(n) => {
                    self.n += n;
                    cx.focus("add");
                    cx.after(50.0, Msg::Late);
                }
                Msg::Late => self.n *= 10,
            }
        }
        fn view(&self, _: &Vx) -> Node<Msg> {
            div().kid(btn("Add two").id("add").on_click(Msg::Add(2))).kid(div().text(format!("{} and {}", self.n, self.ticks)))
        }
        fn state(&self) -> &'static str {
            "idle"
        }
        fn save(&self) -> Value {
            json!({"n": self.n})
        }
        fn animating(&self) -> bool {
            self.n < 100
        }
        fn tick(&mut self, _: &mut Cx<Msg>) {
            self.ticks += 1;
        }
    }

    fn click<M: Clone>(n: &Node<M>, id: &str) -> Option<M> {
        let e = n.el()?;
        if e.get("id") == Some(id) {
            return e.on.iter().find(|(on, _)| *on == On::Click).and_then(|(_, h)| h.run(&Event::default()));
        }
        e.kids.iter().find_map(|k| click(k, id))
    }

    fn play<A: Runs>(mut e: Engine<A>) -> Vec<String> {
        let mut seen = Vec::new();
        let mut late: Vec<Root<A::Msg>> = Vec::new();
        e.configure("{}");
        let keep = |out: Vec<Out<Root<A::Msg>>>, late: &mut Vec<Root<A::Msg>>| {
            let mut names = Vec::new();
            for o in out {
                names.push(match o {
                    Out::Ready => "ready".to_string(),
                    Out::Effect(Effect::After { id, ms, msg }) => {
                        late.push(msg);
                        format!("after {id} {ms}")
                    }
                    Out::Effect(Effect::Focus(id)) => format!("focus {id}"),
                    _ => "other".to_string(),
                });
            }
            names.join(", ")
        };
        let out = e.start(Ok(Default::default()), 0.0);
        seen.push(keep(out, &mut late));
        for now in 1..4 {
            let now = f64::from(now);
            let m = click(&e.view(now), "add").expect("the button is on the screen");
            let out = e.send(m, now);
            seen.push(keep(out, &mut late));
            let out = e.send(late.remove(0), now);
            seen.push(keep(out, &mut late));
            if e.animating() {
                let out = e.tick(now);
                seen.push(keep(out, &mut late));
            }
            seen.push(format!("{} {} {}", text_of(&e.view(now)), e.state(), e.save()));
        }
        seen
    }

    #[test]
    fn an_applet_behind_the_shared_engine_does_the_same() {
        let kv = || Rc::new(Memory::default());
        let alone = play(Engine::<Count>::new(kv(), 7));
        let shared = play(Engine::<Erased>::with(Count::META, Erased::init::<Count>, kv(), 7));
        assert_eq!(alone, shared);
        assert!(alone.iter().any(|s| s.contains("2220 and")), "{alone:?}");
    }

    #[test]
    fn a_message_for_another_applet_is_left_alone() {
        assert_eq!(AnyMsg::of(Msg::Add(1)).into::<Msg>(), Some(Msg::Add(1)));
        assert!(AnyMsg::of("text").into::<Msg>().is_none());
    }
}
