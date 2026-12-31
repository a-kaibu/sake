//! エフェクトの出力を描く性質。

use sake_vector::blit::Composite;
use sake_vector::effect::Recolor;

use super::*;

proptest! {
    #[test]
    fn effects_queue_steps(begun in any::<bool>(), composite in 0u32..2, kind in 0u32..7, shifted in any::<bool>()) {
        let (mut held, mut memory) = world(begun);
        held.effect = Some(match kind {
            0 => Effect::Flood([Real::ONE; 4]),
            1 => Effect::ColorMatrix { matrix: Recolor::IDENTITY, input: BRUSH.0 },
            2 => Effect::ColorMatrix { matrix: Recolor::IDENTITY, input: 0 },
            3 => Effect::Crop { area: [0, 0, 1, 1], input: BRUSH.0 },
            4 => Effect::Composite { mode: Composite::Xor, inputs: [BRUSH.0; 2] },
            5 => Effect::Composite { mode: Composite::Xor, inputs: [BRUSH.0, 0] },
            _ => Effect::Crop { area: [0, 0, 1, 1], input: 0 },
        });
        let offset = if shifted { RECT } else { NONE };
        let image = (TARGET, OUTPUT, offset, NONE, EnumNumber(0), EnumNumber(composite));
        let drawn = !begun || (composite == 0 && ![2, 5, 6].contains(&kind));
        prop_assert_eq!(draw_image(painter(&mut held, &mut memory), image).is_ok(), drawn);
        prop_assert_eq!(held.target.queue.pending(), begun && drawn);
    }
}
