//! エフェクトの出力を描く性質。

use sake_vector::effect::Recolor;

use super::*;

proptest! {
    #[test]
    fn effects_queue_steps(begun in any::<bool>(), composite in 0u32..2, kind in 0u32..3, shifted in any::<bool>()) {
        let (mut held, mut memory) = world(begun);
        held.effect = Some(match kind {
            0 => Effect::Flood([Real::ONE; 4]),
            1 => Effect::ColorMatrix { matrix: Recolor::IDENTITY, input: BRUSH.0 },
            _ => Effect::ColorMatrix { matrix: Recolor::IDENTITY, input: 0 },
        });
        let offset = if shifted { RECT } else { NONE };
        let image = (TARGET, OUTPUT, offset, NONE, EnumNumber(0), EnumNumber(composite));
        let drawn = !begun || (composite == 0 && kind != 2);
        prop_assert_eq!(draw_image(painter(&mut held, &mut memory), image).is_ok(), drawn);
        prop_assert_eq!(held.target.queue.pending(), begun && drawn);
    }
}
