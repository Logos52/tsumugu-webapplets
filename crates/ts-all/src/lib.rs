#![cfg(target_arch = "wasm32")]

#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn tsumugu_applets_start() {
    use ts_core::web::{packs_ahead, register};
    register::<a002_typed_answer_recall::App>();
    register::<a008_listen_and_pick::App>();
    register::<a012_tone_id_drill::App>();
    register::<a013_tone_pair_drill::App>();
    register::<a014_pitch_contour_mirror::App>();
    register::<a018_cloze_card::App>();
    register::<a048_matching_columns::App>();
    register::<a060_sentence_unjumble::App>();
    register::<a077_stroke_order_trace::App>();
    register::<a097_write_from_memory::App>();
    packs_ahead(&["lexicon", "vocab", "sentences", "strokes", "strokes/index", "writing", "book1"]);
}
