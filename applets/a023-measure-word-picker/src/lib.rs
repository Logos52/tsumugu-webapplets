use ts_kit::packs::{ClassifiedNoun, Classifier, ClassifierPack};
use ts_kit::prelude::*;

const ROUND: usize = 10;

const EACH: usize = 2;

const GENERAL: &str = "個";

const OWN_WORD: [&str; 14] = ["本", "隻", "條", "件", "張", "杯", "碗", "雙", "台", "輛", "架", "封", "棵", "把"];

const ALIKE: [&[&str]; 9] = [
    &["張", "片", "條", "塊", "本"],
    &["條", "根", "枝", "支", "把"],
    &["隻", "條", "個", "位"],
    &["台", "輛", "架", "支", "部"],
    &["杯", "瓶", "碗", "個"],
    &["間", "家", "棟", "座"],
    &["件", "條", "雙", "頂", "份"],
    &["棵", "朵", "枝", "顆"],
    &["份", "封", "本", "張"],
];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub noun: String,
    pub options: Vec<String>,
    pub chosen: Option<usize>,
}

impl Item {
    fn new(rng: &mut Rng, pack: &ClassifierPack, noun: &ClassifiedNoun) -> Item {
        let main = noun.accept[0].as_str();
        let counts_itself = |c: &str| noun.w.starts_with(c);
        let fits = |c: &&str| *c != main && !noun.accept.iter().any(|a| a == c) && (*c != GENERAL || OWN_WORD.contains(&main));
        let mut near: Vec<&str> = ALIKE.iter().filter(|g| g.contains(&main)).flat_map(|g| g.iter().copied()).filter(fits).collect();
        let mut far: Vec<&str> = pack.classifiers.iter().map(|c| c.w.as_str()).filter(fits).filter(|c| *c != GENERAL).collect();
        rng.shuffle(&mut near);
        rng.shuffle(&mut far);
        let mut wrong: Vec<String> = vec![];
        let own = pack.classifiers.iter().map(|c| c.w.as_str()).filter(fits).filter(|c| counts_itself(c));
        for c in own.chain(near).chain(far) {
            let same_sound = matches!((c, main), ("枝", "支") | ("支", "枝"));
            let both = |a: &str, b: &str| (c == a && wrong.iter().any(|w| w == b)) || (c == b && wrong.iter().any(|w| w == a));
            if wrong.len() < 3 && !same_sound && !both("枝", "支") && !wrong.iter().any(|w| w == c) {
                wrong.push(c.to_string());
            }
        }
        let (options, _) = pick::mix(rng, main.to_string(), wrong);
        Item { noun: noun.w.clone(), options, chosen: None }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    run: Run,
    items: Vec<Item>,
}

pub struct App {
    pub pack: ClassifierPack,
    pub run: Run,
    pub items: Vec<Item>,
    next: Vec<Item>,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Start,
    Pick(usize),
    Next,
    OnlyMissed,
}

impl App {
    pub fn noun(&self, w: &str) -> Option<&ClassifiedNoun> {
        self.pack.nouns.iter().find(|n| n.w == w)
    }
    fn classifier(&self, w: &str) -> Option<&Classifier> {
        self.pack.classifiers.iter().find(|c| c.w == w)
    }
    pub fn now(&self) -> (&Item, &ClassifiedNoun) {
        let item = &self.items[self.run.at()];
        (item, self.noun(&item.noun).unwrap_or(&self.pack.nouns[0]))
    }

    fn prepare(&mut self, cx: &mut Cx<Msg>) {
        let env = cx.env.clone();
        let past = pick::record(&cx.store, App::META.slug);
        let mut all: Vec<&ClassifiedNoun> = self.pack.nouns.iter().collect();
        cx.rng.shuffle(&mut all);
        let level = |n: &ClassifiedNoun| env.word(&n.w).map_or(9, |w| w.level);
        all.sort_by_cached_key(|n| match past.get(&n.w) {
            Some(s) if *s < 0 => (*s, 0),
            None => (0, level(n)),
            Some(s) => (1 + *s, 0),
        });
        let mut used: BTreeMap<&str, usize> = BTreeMap::new();
        all.retain(|n| {
            let of = used.entry(n.accept[0].as_str()).or_default();
            *of += 1;
            *of <= EACH
        });
        all.truncate(ROUND);
        cx.rng.shuffle(&mut all);
        self.next = all.into_iter().map(|n| Item::new(&mut cx.rng, &self.pack, n)).collect();
        cx.letters(self.next.iter().map(|i| format!("{}{}", i.noun, i.options.concat())).collect::<String>());
    }
    fn begin(&mut self, items: Vec<Item>, cx: &mut Cx<Msg>) {
        self.run = Run::start(items.iter().map(|i| i.noun.clone()).collect(), cx.now);
        self.items = items;
    }

    fn choose(&mut self, i: usize, cx: &mut Cx<Msg>) {
        if self.run.stage != Stage::Ask || i >= self.now().0.options.len() {
            return;
        }
        let at = self.run.at();
        self.items[at].chosen = Some(i);
        let (item, noun) = self.now();
        let (chosen, noun) = (item.options[i].clone(), noun.clone());
        let right = noun.accept.contains(&chosen);
        let ms = self.run.judge(cx, if right { Mark::Right } else { Mark::Wrong }, &format!("opt-{i}"));
        let r = Scored::new(noun.w.as_str()).right(right).error((!right).then_some(ErrorType::Meaning)).ms(ms);
        cx.result(r.word(&noun.w).skill(Skill::Recognise).with("chosen", chosen).with("expected", noun.accept[0].as_str()));
    }

    pub fn why(&self) -> Vec<String> {
        let (item, noun) = self.now();
        let is = |w: &str| self.classifier(w).map(|c| format!("{} is {}.", c.w, c.en));
        let chosen = item.chosen.map(|i| item.options[i].as_str()).filter(|c| !noun.accept.iter().any(|a| a == c));
        let main = noun.accept[0].as_str();
        let mut out: Vec<String> = chosen.and_then(is).into_iter().collect();
        out.extend(noun.exception.clone().or_else(|| is(main)));
        let also: Vec<&str> = noun.accept[1..].iter().map(String::as_str).collect();
        out.extend(noun.taiwan.clone().or_else(|| (!also.is_empty()).then(|| format!("Also used: {}.", also.join(", ")))));
        out
    }
}

fn said(env: &Env, classifier: &str, noun: &str, joined: bool) -> Vec<Syl> {
    let syl: Vec<Syl> = ["一", classifier, noun].iter().flat_map(|w| zh::syl(env, w)).collect();
    if joined { zh::as_said(&format!("一{classifier}{noun}"), &syl) } else { syl }
}

impl Applet for App {
    type Msg = Msg;
    const META: Meta = Meta {
        no: 23,
        slug: "measure-word-picker",
        title: "Measure words",
        how: "In Chinese a measure word stands between a number and a thing. Look at the thing and choose the measure word that it takes.",
        packs: &["classifiers"],
        states: &["idle", "choosing", "feedback", "done", "error"],
        keys: &[Keys::Numbers],
        note: "",
    };
    const CSS: &'static str = include_str!("style.css");

    fn init(cx: &mut Cx<Msg>, saved: Option<Value>) -> Result<Self, Fault> {
        let mut pack: ClassifierPack = cx.env.pack("classifiers")?;
        pack.nouns.retain(|n| !n.accept.is_empty());
        if pack.nouns.is_empty() || pack.classifiers.len() < 4 {
            return Err(Fault::pack("classifiers", "it has no things to count"));
        }
        let mut app = App { pack, run: Run::default(), items: vec![], next: vec![] };
        let good = |i: &Item| {
            let known = app.noun(&i.noun).is_some_and(|n| i.options.contains(&n.accept[0]));
            known && i.chosen.is_none_or(|c| c < i.options.len())
        };
        if let Some(s) = saved.and_then(|v| serde_json::from_value::<Saved>(v).ok())
            && s.items.iter().map(|i| &i.noun).eq(&s.run.ids)
            && s.items.is_empty() == (s.run.stage == Stage::Idle)
            && s.items.iter().all(good)
        {
            (app.run, app.items) = (s.run, s.items);
            app.run.resume(cx.now);
        }
        if matches!(app.run.stage, Stage::Idle | Stage::Done) {
            app.prepare(cx);
        }
        Ok(app)
    }

    fn update(&mut self, msg: Msg, cx: &mut Cx<Msg>) {
        match msg {
            Msg::Start => {
                let items = std::mem::take(&mut self.next);
                self.begin(items, cx);
            }
            Msg::OnlyMissed => {
                let missed = self.run.missed();
                let mut nouns: Vec<ClassifiedNoun> = missed.into_iter().filter_map(|w| self.noun(w)).cloned().collect();
                cx.rng.shuffle(&mut nouns);
                let items = nouns.iter().map(|n| Item::new(&mut cx.rng, &self.pack, n)).collect();
                self.begin(items, cx);
            }
            Msg::Pick(i) => self.choose(i, cx),
            Msg::Next => {
                if self.run.next(cx, json!({})) {
                    self.prepare(cx);
                }
            }
        }
    }

    fn view(&self, vx: &Vx) -> Node<Msg> {
        match self.run.stage {
            Stage::Idle => {
                start("You see a thing. Choose the measure word that it takes after a number.", Msg::Start).sign("shapes").view()
            }
            Stage::Done => {
                let row = |w: &str| {
                    let n = self.noun(w)?;
                    let main = n.accept[0].as_str();
                    let phrase = zh::cells(&format!("一{main}{w}"), &said(vx.env, main, w, true), vx.ruby).class("small");
                    Some(span().class("row grow").kid(phrase).kid(span().class("grow").text(n.en.clone())))
                };
                end(&self.run, Msg::Start)
                    .review("Look at these again", self.run.missed().into_iter().filter_map(row).collect())
                    .only_missed(Msg::OnlyMissed)
                    .view()
            }
            stage => self.question(vx, stage == Stage::Told),
        }
    }

    fn state(&self) -> &'static str {
        match self.run.stage {
            Stage::Idle => "idle",
            Stage::Ask => "choosing",
            Stage::Told => "feedback",
            Stage::Done => "done",
        }
    }

    fn save(&self) -> Value {
        json!(Saved { run: self.run.clone(), items: self.items.clone() })
    }
}

impl App {
    fn question(&self, vx: &Vx, told: bool) -> Node<Msg> {
        let (item, noun) = self.now();
        let of = |w: &str| zh::syl(vx.env, w);
        let picked = item.chosen.map(|i| item.options[i].as_str()).filter(|c| noun.accept.iter().any(|a| a == c));
        let shown = picked.unwrap_or(noun.accept[0].as_str());
        let phrase = format!("一{shown}{}", noun.w);
        let cells = zh::cells_blank(&phrase, &said(vx.env, shown, &noun.w, told), vx.ruby, if told { usize::MAX } else { 1 });
        let mut list = options("Which measure word?", Msg::Pick).cols(4).chosen(item.chosen);
        for c in &item.options {
            list = list.word(c, &of(c), vx.ruby);
        }
        if told {
            let right: Vec<usize> = (0..item.options.len()).filter(|i| noun.accept.contains(&item.options[*i])).collect();
            list = list.reveal(&right);
        }
        let body = div()
            .class("scene")
            .kid(h2("Which measure word?").class("ask"))
            .kid(div().class("counted").class_if(told, "told").style(format!("--n:{}", phrase.chars().count())).kid(cells))
            .kid(p(noun.en.clone()).class("means"))
            .kid(list.view());
        screen::scene(self.run.strip(), body, if told { self.verdict() } else { empty() })
    }

    fn verdict(&self) -> Node<Msg> {
        let right = self.run.told() == Some(Mark::Right);
        let mut v = verdict(right, if right { "Right" } else { "Not this one" });
        for line in self.why() {
            v = v.kid(el("p").kid(zh::mixed(&line)));
        }
        v.next(if self.run.is_last() { "See the result" } else { "Next" }, Msg::Next).view()
    }
}

ts_kit::applet!(App);
