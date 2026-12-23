use ts_core::prelude::*;

pub fn day(vx: &Vx, at: f64) -> String {
    ts_core::time::day_label(at, vx.offset_min)
}

pub fn example_banner<M: Clone>(leave: M) -> Node<M> {
    div()
        .class("banner")
        .kid(span().text("An example, not your results."))
        .kid(btn("Leave").aria("Leave the example").class("quiet").id("leave").on_click(leave))
}

pub fn lesson_heading<M>(l: LessonRef) -> Node<M> {
    let all = Vx::citation(l);
    let name = format!("Book {}, Lesson {}", l.book, l.lesson);
    let (before, after) = all.split_once(&name).unwrap_or((&all, ""));
    h3(before.to_string()).class("cited").kid(strong(name.clone())).text(after.to_string())
}

pub fn tries<M>(title: &'static str, buttons: Vec<Node<M>>, note: impl Into<Str>) -> Node<M> {
    div().class("tries").kid(h3(title)).kid(div().class("choices").kids(buttons)).kid(p(note).role("status"))
}

pub fn dated<M>(title: &'static str, rows: Vec<(String, Node<M>)>) -> Node<M> {
    when(!rows.is_empty(), || {
        let row = |(when, what)| li().kid(span().class("when").text(when)).kid(span().class("grow").kid(what));
        div().class("col").kid(h3(title)).kid(ul().class("list dated").kids(rows.into_iter().map(row)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_heading_of_a_lesson_is_the_whole_citation() {
        fn read(n: &Node<()>, out: &mut String) {
            match n {
                Node::Text(t) => out.push_str(t),
                Node::El(e) => e.kids.iter().for_each(|k| read(k, out)),
                Node::Empty => {}
            }
        }
        let l = LessonRef { book: 2, lesson: 11 };
        let mut said = String::new();
        read(&lesson_heading(l), &mut said);
        assert_eq!(said, Vx::citation(l));
    }
}
