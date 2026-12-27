use crate::pick;
use ts_core::prelude::*;
use ts_packs::BookPack;

pub const EVERYDAY: u8 = 0;

const FIRST_LESSON: u8 = 1;

#[derive(Clone, Debug, Default)]
pub struct Source {
    pub lesson: u8,
    pub chosen: u8,
    pub page: String,
    own: Vec<Word>,
}

impl Source {
    pub fn new(env: &Env, book: &BookPack) -> Source {
        let given: Vec<String> = env.option("words", vec![]);
        let first = if env.config.vocab.is_some() { EVERYDAY } else { FIRST_LESSON };
        let lesson = env.option("lesson", first);
        let of_the_book = |w: &String| book.lessons.iter().find_map(|l| words(env, book, l.lesson).into_iter().find(|x| x.w == *w));
        let own: Vec<Word> =
            given.iter().filter_map(|w| env.words.iter().find(|x| x.w == *w).cloned().or_else(|| of_the_book(w))).collect();
        let page = match (own.is_empty(), env.config.flag("stay")) {
            (false, _) => given.join(" "),
            (true, true) => format!("lesson {lesson}"),
            (true, false) => String::new(),
        };
        let chosen = if page.is_empty() { lesson } else { first };
        Source { lesson, chosen, page, own }
    }

    pub fn stays(&self) -> bool {
        !self.page.is_empty()
    }

    pub fn choose(&mut self, lesson: u8) {
        self.chosen = lesson;
        if !self.stays() {
            self.lesson = lesson;
        }
    }

    pub fn words(&self, env: &Env, book: &BookPack, lesson: u8) -> Vec<Word> {
        if self.own.is_empty() { words(env, book, lesson) } else { self.own.clone() }
    }

    pub fn chooser<M>(&self, env: &Env, book: &BookPack, pick: impl Fn(u8) -> M + 'static) -> Node<M> {
        when(!self.stays(), || chooser(env, book, self.lesson, pick))
    }
}

pub fn words(env: &Env, book: &BookPack, lesson: u8) -> Vec<Word> {
    let Some(of) = book.lessons.iter().find(|l| l.lesson == lesson) else {
        return env.words.clone();
    };
    let word = |w: &ts_packs::BookWord| {
        let syl = ts_lang::syllable::parse_pinyin(&w.py)?;
        let zy = syl.iter().map(Syl::zhuyin).collect::<Vec<_>>().join(" ");
        Some(Word {
            id: format!("b{}l{lesson}-{}", book.book, w.w),
            w: w.w.clone(),
            syl,
            zy,
            py: w.py.clone(),
            en: w.en.clone(),
            level: 1,
            lesson: Some(LessonRef { book: book.book, lesson }),
            audio: w.audio.clone(),
            parts: w.parts.clone(),
            ..Word::default()
        })
    };
    of.words.iter().filter_map(word).collect()
}

pub fn too_near(book: &BookPack, a: &Word, b: &Word) -> bool {
    let listed = |w: &Word, of: &[String]| of.contains(&w.w);
    a.w == b.w || a.syl == b.syl || pick::same_meaning(&a.en, &b.en) || book.near.iter().any(|of| listed(a, of) && listed(b, of))
}

fn chooser<M>(env: &Env, book: &BookPack, lesson: u8, pick: impl Fn(u8) -> M + 'static) -> Node<M> {
    let option = |n: u8, name: String| el("option").attr("value", n.to_string()).text(name);
    let everyday = if env.config.vocab.is_some() { "Your own words" } else { "Everyday words" };
    let lessons = book.lessons.iter().map(|l| option(l.lesson, format!("Lesson {}: {}", l.lesson, l.title)));
    let goal = book.lessons.iter().find(|l| l.lesson == lesson).map(|l| l.goal.clone());
    let list = el("select")
        .id("words-from")
        .aria("Words from")
        .kid(option(EVERYDAY, everyday.into()))
        .kid(el("optgroup").attr("label", format!("Book {}", book.book)).kids(lessons))
        .value(lesson.to_string())
        .on_input(move |v| pick(v.parse().unwrap_or(EVERYDAY)));
    div()
        .class("set from")
        .kid(h3("Words from"))
        .kid(div().class("pick").kid(list).kid(icon("down")))
        .kid(goal.map_or_else(empty, |g| p(g).class("goal")))
}
