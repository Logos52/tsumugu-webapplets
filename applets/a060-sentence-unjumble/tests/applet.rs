use a060_sentence_unjumble::*;
use ts_kit::host::{TestHost, shared_checks};
use ts_kit::prelude::*;

type Host = TestHost<App>;

#[test]
fn shared() {
    shared_checks::<App>(play);
}

fn lay(h: &mut Host, order: &[usize]) {
    for word in order {
        let tile = h.app().now().0.mix.iter().position(|m| m == word).unwrap();
        h.click_id(&format!("tile-{tile}"));
    }
}

fn play(h: &mut Host) {
    h.click("Start");
    while h.state() == "ordering" {
        let n = h.app().now().1.words().len();
        lay(h, &(0..n).collect::<Vec<_>>());
        h.click("Check");
        h.key("Enter");
    }
}
