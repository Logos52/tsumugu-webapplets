//! Pick one of several. Number keys press the options.

use ts_core::prelude::*;

pub struct Options<M> {
    label: Str,
    pick: Rc<dyn Fn(usize) -> M>,
    of: Vec<(Str, Node<M>)>,
    cols: u8,
    chosen: Option<usize>,
    right: Option<Vec<usize>>,
    off: bool,
    id: &'static str,
}

/// Options for one question. `label` names the group for a screen reader, usually the
/// question. `pick` gives the message for the option with that index.
pub fn options<M>(label: impl Into<Str>, pick: impl Fn(usize) -> M + 'static) -> Options<M> {
    Options { label: label.into(), pick: Rc::new(pick), of: vec![], cols: 2, chosen: None, right: None, off: false, id: "opt" }
}

impl<M: Clone> Options<M> {
    /// Adds an option. `name` is what a screen reader says and must contain the visible text.
    pub fn add(mut self, name: impl Into<Str>, face: Node<M>) -> Self {
        self.of.push((name.into(), face));
        self
    }
    /// Adds an option that is plain English text.
    pub fn words(self, s: impl Into<Str>) -> Self {
        let s = s.into();
        self.add(s.clone(), span().text(s))
    }
    /// Adds an option that is a Chinese word without its meaning.
    pub fn word(self, w: &str, syl: &[Syl], ruby: Ruby) -> Self {
        self.add(w.to_string(), zh::chars(w, syl, ruby).zh())
    }
    /// Columns, 1 to 5. Narrow screens use fewer.
    pub fn cols(mut self, n: u8) -> Self {
        self.cols = n;
        self
    }
    /// The option the learner chose.
    pub fn chosen(mut self, i: Option<usize>) -> Self {
        self.chosen = i;
        self
    }
    /// Shows which options are right. The options can no longer be pressed.
    pub fn reveal(mut self, right: &[usize]) -> Self {
        self.right = Some(right.to_vec());
        self
    }
    /// Cannot be pressed yet, for example before the sound has played.
    pub fn off(mut self, yes: bool) -> Self {
        self.off = yes;
        self
    }
    /// Start of each option's id, when a screen has two groups. The default is "opt".
    pub fn id(mut self, id: &'static str) -> Self {
        self.id = id;
        self
    }
    pub fn view(self) -> Node<M> {
        let many = match self.cols {
            1 => "one",
            3 => "three",
            4 => "four",
            5 => "five",
            _ => "",
        };
        let told = self.right.is_some();
        let single = self.chosen.is_some() && !told;
        div().class("opts").class(many).role("group").aria(self.label).kids(self.of.into_iter().enumerate().map(|(i, (name, face))| {
            let (mut state, mut tag) = ("", "");
            if let Some(r) = &self.right {
                (state, tag) = match (r.contains(&i), self.chosen == Some(i)) {
                    (true, true) => ("right", "Right"),
                    (true, false) => ("right", "Right answer"),
                    (false, true) => ("wrong", "Your answer"),
                    (false, false) => ("dim", ""),
                };
            }
            let name: Str = if tag.is_empty() { name } else { format!("{name}. {tag}").into() };
            let m = (self.pick)(i);
            button()
                .class("opt")
                .class(state)
                .id(format!("{}-{i}", self.id))
                .aria(name)
                .attr_if(single || self.chosen == Some(i), "aria-pressed", if self.chosen == Some(i) { "true" } else { "false" })
                .attr_if(i < 9, "data-hotkey", (i + 1).to_string())
                .disabled(told || self.off)
                .kid(when(i < 9, || span().class("n").hidden_from_readers().text((i + 1).to_string())))
                .kid(face)
                .kid(when(!tag.is_empty(), || span().class("tag").hidden_from_readers().text(tag)))
                .on_click(m)
        }))
    }
}
