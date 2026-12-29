use crate::run::{Mark, Run, Stage};
use crate::screen;
use ts_core::prelude::*;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sorting {
    pub run: Run,
    pub groups: Vec<String>,
    pub right: Vec<usize>,
    pub chosen: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sorted {
    pub id: String,
    pub group: usize,
    pub right: bool,
    pub ms: f64,
}

pub struct Group<M> {
    pub name: Str,
    pub head: Node<M>,
}

impl Sorting {
    pub fn new(groups: Vec<String>, of: Vec<(String, usize)>, now: f64) -> Sorting {
        let (ids, right) = of.into_iter().unzip();
        Sorting { run: Run::start(ids, now), groups, right, chosen: None }
    }

    pub fn fits(&self) -> bool {
        self.right.len() == self.run.ids.len()
            && self.right.iter().chain(&self.chosen).all(|g| *g < self.groups.len())
            && (self.run.told() == Some(Mark::Wrong)) == self.chosen.is_some()
    }

    pub fn group(&self) -> usize {
        self.right.get(self.run.at()).copied().unwrap_or(0)
    }

    pub fn last(&self) -> Option<&str> {
        let i = self.run.marks.len().checked_sub(1)?;
        (self.run.marks[i] == Mark::Right).then(|| self.run.ids[i].as_str())
    }

    pub fn put<M: 'static>(&mut self, group: usize, cx: &mut Cx<M>) -> Option<Sorted> {
        if self.run.stage != Stage::Ask || group >= self.groups.len() {
            return None;
        }
        let right = group == self.group();
        let id = self.run.id().to_string();
        let ms = self.run.judge(cx, if right { Mark::Right } else { Mark::Wrong }, &format!("group-{group}"));
        self.chosen = (!right).then_some(group);
        if !self.goes_on() {
            cx.focus("next");
        }
        Some(Sorted { id, group, right, ms })
    }

    pub fn goes_on(&self) -> bool {
        self.run.told() == Some(Mark::Right) && !self.run.is_last()
    }

    pub fn go_on<M: 'static>(&mut self, cx: &mut Cx<M>) -> bool {
        self.chosen = None;
        self.run.next(cx, json!({}))
    }

    pub fn missed(&self) -> Vec<(String, usize)> {
        let missed = self.run.missed();
        self.run.ids.iter().zip(&self.right).filter(|(id, _)| missed.contains(&id.as_str())).map(|(id, g)| (id.clone(), *g)).collect()
    }

    pub fn view<M: Clone + 'static>(
        &self,
        ask: &'static str,
        face: impl Fn(&str, bool) -> Node<M>,
        groups: Vec<Group<M>>,
        put: impl Fn(usize) -> M + 'static,
        dock: Node<M>,
    ) -> Node<M> {
        let told = self.run.stage == Stage::Told;
        let put: Rc<dyn Fn(usize) -> M> = Rc::new(put);
        let sorted = self.run.marks.len() - usize::from(told);
        let id = self.run.id();
        let card = div().class("tile card-now").class_if(told, "still").key(format!("t-{id}")).id("card").kid(face(id, told));
        let card = if told { card.attr("data-tile", id.to_string()) } else { card.drag(id.to_string()) };
        let boxes = groups.into_iter().enumerate().map(|(g, group)| {
            let inside: Vec<&String> = self.run.ids[..sorted].iter().zip(&self.right).filter(|(_, r)| **r == g).map(|(id, _)| id).collect();
            let mut name = group.name.to_string();
            if !inside.is_empty() {
                name = format!("{name}: {}", inside.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(" "));
            }
            let name = match (told, self.chosen == Some(g), self.group() == g) {
                (true, true, _) => format!("{name}. Your answer"),
                (true, _, true) => format!("{name}. Right answer"),
                _ => name,
            };
            let (put, want) = (put.clone(), id.to_string());
            let m = put(g);
            let tiles = inside
                .into_iter()
                .map(|id| span().class("tile still").key(format!("t-{id}")).attr("data-tile", id.clone()).kid(face(id, true)));
            let tag = match (told, self.group() == g, self.chosen == Some(g)) {
                (true, true, _) => Some("check"),
                (true, _, true) => Some("cross"),
                _ => None,
            };
            let tag = tag.map_or_else(empty, |i| span().class("tag").hidden_from_readers().kid(icon(i)));
            let node = button()
                .class("group")
                .class_if(told && self.group() == g, "right")
                .class_if(told && self.chosen == Some(g), "wrong")
                .id(format!("group-{g}"))
                .key(format!("g{g}"))
                .aria(name)
                .attr_if(g < 9, "data-hotkey", (g + 1).to_string())
                .disabled(told)
                .kid(span().class("name").kid(group.head))
                .kid(span().class("in").kids(tiles))
                .kid(tag);
            if told {
                node
            } else {
                node.class("zone").zone(format!("group-{g}"), move |e| (e.payload == want).then(|| put(g))).on_click(m)
            }
        });
        let body = div()
            .class("scene top sorting")
            .attr("data-fly", "")
            .kid(h2(ask).class("ask"))
            .kid(card)
            .kid(div().class("groups").style(format!("--n:{}", self.groups.len())).kids(boxes));
        screen::scene(self.run.strip(), body, dock)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_round_must_fit_its_groups() {
        let of = |g: usize| ("a".to_string(), g);
        let ok = Sorting::new(vec!["x".into(), "y".into()], vec![of(0), of(1)], 0.0);
        assert!(ok.fits());
        assert!(!Sorting::new(vec!["x".into()], vec![of(1)], 0.0).fits());
        assert!(!Sorting { chosen: Some(0), ..ok.clone() }.fits());
        assert_eq!((ok.group(), ok.last()), (0, None));
    }
}
