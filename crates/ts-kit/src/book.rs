use crate::pick;
use ts_core::prelude::*;

pub fn too_near(env: &Env, a: &Word, b: &Word) -> bool {
    a.w == b.w || a.syl == b.syl || pick::same_meaning(&a.en, &b.en) || listed_as_near(env, a, b)
}

pub fn listed_as_near(env: &Env, a: &Word, b: &Word) -> bool {
    env.book.iter().flat_map(|book| &book.near).any(|of| of.contains(&a.w) && of.contains(&b.w))
}

pub fn chooser<M>(env: &Env, pick: impl Fn(u8) -> M + 'static) -> Node<M> {
    let Some(book) = env.book.as_ref().filter(|_| env.page.is_empty()) else { return empty() };
    let option = |n: u8, name: String| el("option").attr("value", n.to_string()).text(name);
    let everyday = if env.config.vocab.is_some() { "Your own words" } else { "Everyday words" };
    let lessons = book.lessons.iter().map(|l| option(l.lesson, format!("Lesson {}: {}", l.lesson, l.title)));
    let goal = book.lessons.iter().find(|l| l.lesson == env.from).map(|l| l.goal.clone());
    let list = el("select")
        .id("words-from")
        .aria("Words from")
        .kid(option(EVERYDAY, everyday.into()))
        .kid(el("optgroup").attr("label", format!("Book {}", book.book)).kids(lessons))
        .value(env.from.to_string())
        .on_input(move |v| pick(v.parse().unwrap_or(EVERYDAY)));
    div()
        .class("set from")
        .kid(h3("Words from"))
        .kid(div().class("pick").kid(list).kid(icon("down")))
        .kid(goal.map_or_else(empty, |g| p(g).class("goal")))
}
