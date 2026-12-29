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
    register::<a023_measure_word_picker::App>();
    register::<a028_sentence_dictation::App>();
    register::<a041_word_bank_sentence::App>();
    register::<a048_matching_columns::App>();
    register::<a060_sentence_unjumble::App>();
    register::<a061_insert_the_particle::App>();
    register::<a077_stroke_order_trace::App>();
    register::<a079_stroke_order_rules::App>();
    register::<a080_next_stroke_prediction::App>();
    register::<a082_taiwan_stroke_order_note::App>();
    register::<a085_fading_trace::App>();
    register::<a097_write_from_memory::App>();
    register::<a098_listen_and_write::App>();
    register::<a100_missing_character::App>();
    register::<a103_sound_series_explorer::App>();
    register::<a104_semantic_family_sort::App>();
    register::<a105_build_a_character::App>();
    register::<a106_look_alike_discriminator::App>();
    register::<a110_layout_sorter::App>();
    packs_ahead(&[
        "lexicon",
        "vocab",
        "sentences",
        "strokes",
        "strokes/index",
        "strokes/parts",
        "writing",
        "book1",
        "classifiers",
        "grammar",
        "components",
    ]);
}
