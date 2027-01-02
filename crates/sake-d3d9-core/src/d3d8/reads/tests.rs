use proptest::prelude::*;

use super::observed;
use crate::common::shader::vs::Outputs;
use crate::d3d8::state::tests::PLAIN;
use crate::d3d8::state::{Key, State, Values};

/// 0 番の段が `color` と `alpha` の引数をそのまま選び、後の段は無い装置。テクスチャは据えてある。
fn selecting(color: u32, alpha: u32) -> State {
    let mut state = State::new(Values::new(), PLAIN);
    let words = [(1, 2), (2, color), (4, 2), (5, alpha), (28, 1)];
    for (index, word) in words {
        let _before = state.put(Key::Stage(0, index), vec![word]);
    }
    let _before = state.put(Key::Stage(1, 1), vec![1]);
    let _before = state.put(Key::Texture(0), vec![7]);
    state
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn an_unread_component_cannot_reach_a_pixel(diffuse in 0u32..16, color in 0u32..4, alpha in 0u32..4) {
        let mut written = Outputs::default();
        written.colors[0].written = diffuse.try_into().unwrap();
        // D3DTA_DIFFUSE・CURRENT は 0 番の段では頂点の色、TEXTURE と TFACTOR は違う。
        let state = selecting(color, alpha);
        let partial = diffuse != 0 && diffuse != 15;
        let missing_rgb = partial && diffuse & 7 != 7;
        let missing_alpha = partial && diffuse & 8 == 0;
        let reads = (color < 2 && missing_rgb) || (alpha < 2 && missing_alpha);
        prop_assert_eq!(observed(&state, &written), reads);
    }
}
