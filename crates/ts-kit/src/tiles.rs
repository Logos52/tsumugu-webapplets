use ts_core::prelude::*;

pub struct Face<M> {
    pub name: Str,
    pub node: Node<M>,

    pub role: Option<Role>,

    pub mark: Option<bool>,
}

impl<M> Face<M> {
    pub fn word(vx: &Vx, t: &Tok) -> Face<M> {
        let gloss = vx.env.gloss(t);
        let name = if gloss.is_empty() { t.w.clone() } else { format!("{}, {gloss}", t.w) };
        Face { name: name.into(), node: zh::chars(&t.w, &vx.env.lex.syllables(t), vx.ruby_for(&t.w)).zh(), role: None, mark: None }
    }

    pub fn bare(vx: &Vx, t: &Tok) -> Face<M> {
        Face { name: t.w.clone().into(), ..Face::word(vx, t) }
    }

    pub fn line(vx: &Vx, t: &[Tok], en: &str) -> Face<M> {
        let node =
            span().class("col grow").kid(zh::line(t).plain().view(vx).class("small")).kid(span().class("en muted").text(en.to_string()));
        Face { name: format!("{}. {en}", ts_packs::text(t)).into(), node, role: None, mark: None }
    }
    pub fn role(mut self, r: Option<Role>) -> Self {
        self.role = r;
        self
    }
    pub fn mark(mut self, m: Option<bool>) -> Self {
        self.mark = m;
        self
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Tiles {
    pub bank: Vec<usize>,
    pub row: Vec<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TilesMsg {
    Tap(usize),

    Put(usize, usize),

    Back(usize),

    Move(usize, isize),
}

impl Tiles {
    pub fn bank(order: Vec<usize>) -> Tiles {
        Tiles { bank: order, row: vec![] }
    }

    pub fn list(order: Vec<usize>) -> Tiles {
        Tiles { bank: vec![], row: order }
    }

    pub fn left(&self) -> usize {
        self.bank.iter().filter(|i| !self.row.contains(i)).count()
    }

    pub fn update<M: 'static>(&mut self, m: TilesMsg, cx: &mut Cx<M>) {
        let free = |row: &[usize], bank: &[usize]| bank.iter().copied().find(|i| !row.contains(i));
        if let TilesMsg::Tap(i) | TilesMsg::Put(i, _) = m
            && !self.bank.contains(&i)
            && !self.row.contains(&i)
        {
            return;
        }
        match m {
            TilesMsg::Tap(i) => {
                if let Some(at) = self.row.iter().position(|x| *x == i) {
                    if self.bank.is_empty() {
                        return;
                    }
                    self.row.remove(at);
                    cx.sfx(Sfx::Pick);
                    cx.focus(format!("tile-{i}"));
                } else {
                    self.row.push(i);
                    cx.sfx(Sfx::Drop);

                    let from = self.bank.iter().position(|x| *x == i).unwrap_or(0);
                    let next = free(&self.row, &self.bank[from..]).or_else(|| free(&self.row, &self.bank));
                    cx.focus(next.map_or("check".to_string(), |n| format!("tile-{n}")));
                }
            }
            TilesMsg::Put(i, at) => {
                let was = self.row.iter().position(|x| *x == i);
                self.row.retain(|x| *x != i);
                let at = at.min(self.row.len());
                self.row.insert(at, i);
                if was != Some(at) {
                    cx.sfx(Sfx::Drop);
                }
                if !self.bank.is_empty() && free(&self.row, &self.bank).is_none() {
                    cx.focus("check");
                }
            }
            TilesMsg::Back(i) => {
                if !self.bank.is_empty() && self.row.contains(&i) {
                    self.row.retain(|x| *x != i);
                    cx.sfx(Sfx::Pick);
                }
            }
            TilesMsg::Move(i, by) => {
                let Some(at) = self.row.iter().position(|x| *x == i) else { return };
                let to = at.saturating_add_signed(by).min(self.row.len() - 1);
                if to == at {
                    return;
                }
                let t = self.row.remove(at);
                self.row.insert(to, t);
                cx.sfx(Sfx::Tap);
                cx.focus(format!("tile-{i}"));
                cx.announce(format!("Position {} of {}", to + 1, self.row.len()));
            }
        }
    }

    fn tile<M: Clone + 'static>(&self, i: usize, f: Face<M>, open: bool, wrap: &Rc<dyn Fn(TilesMsg) -> M>, wide: bool) -> Node<M> {
        let at = self.row.iter().position(|x| *x == i);
        let mut name = f.name.to_string();
        if let Some(at) = at {
            name = format!("{name}. Position {} of {}", at + 1, self.row.len());
        }
        if let Some(ok) = f.mark {
            name = format!("{name}. {}", if ok { "Right" } else { "Wrong" });
        }
        let mut n = button().class("tile").class_if(wide, "wide").id(format!("tile-{i}")).key(format!("t{i}")).aria(name);
        if let Some(r) = f.role {
            n = n.class("tinted").class(&format!("role-{}", role_class(r)));
        }
        n = match f.mark {
            Some(true) => n.class("right"),
            Some(false) => n.class("wrong"),
            None => n,
        };
        if !open {
            return n.class("still").disabled(true).attr("data-tile", i.to_string()).kid(f.node);
        }
        n = n.drag(i.to_string());
        let reorder = self.bank.is_empty();
        if !reorder {
            n = n.on_click(wrap(TilesMsg::Tap(i)));
        }
        if at.is_some() {
            let wrap = wrap.clone();
            n = n.on_key(move |e| {
                let by = match e.key.as_str() {
                    "ArrowLeft" | "ArrowUp" => -1,
                    "ArrowRight" | "ArrowDown" => 1,
                    _ => return None,
                };
                Some(wrap(TilesMsg::Move(i, by)))
            });
            if !reorder && self.row.last() == Some(&i) {
                n = n.hotkey("Backspace");
            }
        } else if let Some(k) = self.bank.iter().position(|x| *x == i).filter(|k| *k < 9) {
            n = n.hotkey((k + 1).to_string());
        }
        n.kid(when(wide && reorder, || {
            span()
                .class("grip")
                .hidden_from_readers()
                .kid(svg(24.0, 24.0).class("icon").hidden_from_readers().kid(sv("path").attr("d", "M5 9h14M5 15h14")))
        }))
        .kid(f.node)
    }

    pub fn view<M: Clone + 'static>(
        &self,
        open: bool,
        hint: &'static str,
        face: impl Fn(usize) -> Face<M>,
        wrap: impl Fn(TilesMsg) -> M + 'static,
    ) -> Node<M> {
        let wrap: Rc<dyn Fn(TilesMsg) -> M> = Rc::new(wrap);
        let (w1, w2) = (wrap.clone(), wrap);
        div().class("col wide").attr("data-fly", "").kid(self.row_view(open, hint, &face, move |m| w1(m))).kid(self.bank_view(
            open,
            &face,
            move |m| w2(m),
        ))
    }

    pub fn row_view<M: Clone + 'static>(
        &self,
        open: bool,
        hint: &'static str,
        face: impl Fn(usize) -> Face<M>,
        wrap: impl Fn(TilesMsg) -> M + 'static,
    ) -> Node<M> {
        let wrap: Rc<dyn Fn(TilesMsg) -> M> = Rc::new(wrap);
        let w = wrap.clone();
        let mut rail = div().class("rail").attr("data-hint", hint).role("group").aria("Your answer").id("row");
        if open {
            let drop = move |e: &Event| e.payload.parse().ok().map(|i| w(TilesMsg::Put(i, e.index)));
            rail = rail.class("zone").attr("data-ordered", "").zone("row", drop);
        }
        rail.kids(self.row.iter().map(|i| self.tile(*i, face(*i), open, &wrap, false)))
    }

    pub fn bank_view<M: Clone + 'static>(
        &self,
        open: bool,
        face: impl Fn(usize) -> Face<M>,
        wrap: impl Fn(TilesMsg) -> M + 'static,
    ) -> Node<M> {
        let wrap: Rc<dyn Fn(TilesMsg) -> M> = Rc::new(wrap);
        let w = wrap.clone();
        let mut bank = div().class("bank").role("group").aria("Tiles to use").id("bank");
        if open {
            bank = bank.class("zone").zone("bank", move |e: &Event| e.payload.parse().ok().map(|i| w(TilesMsg::Back(i))));
        }
        bank.kids(self.bank.iter().map(|i| {
            if self.row.contains(i) {
                let f = face(*i);
                return span().class("tile used").key(format!("u{i}")).hidden_from_readers().kid(f.node);
            }
            self.tile(*i, face(*i), open, &wrap, false)
        }))
    }

    pub fn list_view<M: Clone + 'static>(
        &self,
        open: bool,
        face: impl Fn(usize) -> Face<M>,
        wrap: impl Fn(TilesMsg) -> M + 'static,
    ) -> Node<M> {
        let wrap: Rc<dyn Fn(TilesMsg) -> M> = Rc::new(wrap);
        let w = wrap.clone();
        let mut list = div().class("col wide").role("group").aria("Put these in order").id("row").attr("data-fly", "");
        if open {
            list = list
                .class("zone")
                .attr("data-ordered", "")
                .zone("row", move |e| e.payload.parse().ok().map(|i| w(TilesMsg::Put(i, e.index))));
        }
        list.kids(self.row.iter().map(|i| self.tile(*i, face(*i), open, &wrap, true)))
    }
}

pub fn role_class(r: Role) -> &'static str {
    match r {
        Role::Subject => "subject",
        Role::Time => "time",
        Role::Place => "place",
        Role::Manner => "manner",
        Role::Verb => "verb",
        Role::Object => "object",
        Role::Complement => "complement",
        Role::Marker => "marker",
        Role::Particle => "particle",
        Role::Adverb => "adverb",
        Role::Auxiliary => "auxiliary",
        Role::Number => "number",
        Role::Measure => "measure",
        Role::Connector => "connector",
        Role::Question => "question",
        Role::Adjective => "adjective",
        Role::Punct => "punct",
    }
}
