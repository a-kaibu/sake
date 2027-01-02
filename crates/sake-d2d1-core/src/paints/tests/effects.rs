//! エフェクトの出力を描く性質。

use sake_vector::blit::Composite;
use sake_vector::effect::Recolor;
use sake_vector::effect::noise::Turbulence;
use sake_vector::effect::neighborhood::{Convolve, Neighborhood};
use sake_vector::effect::blends::Blend;
use sake_vector::effect::shapes::{Warp, Scaling};
use sake_vector::effect::spread::Spread;
use sake_vector::picture::Extend;
use sake_vector::effect::tones::Tone;
use sake_vector::effect::transfer::{Line, Transfer};

use super::*;

proptest! {
    #[test]
    fn effects_queue_steps(begun in any::<bool>(), composite in 0u32..2, kind in 0u32..25, shifted in any::<bool>()) {
        let (mut held, mut memory) = world(begun);
        held.effect = Some(match kind {
            0 => Effect::Flood([Real::ONE; 4]),
            1 => Effect::ColorMatrix { matrix: Recolor::IDENTITY, input: BRUSH.0 },
            2 => Effect::ColorMatrix { matrix: Recolor::IDENTITY, input: 0 },
            3 => Effect::Crop { area: [0, 0, 4, 4], hard: false, input: BRUSH.0 },
            4 => Effect::Composite { mode: Composite::Xor, inputs: [BRUSH.0; 2] },
            5 => Effect::Composite { mode: Composite::Xor, inputs: [BRUSH.0, 0] },
            6 => Effect::Crop { area: [0, 0, 4, 4], hard: false, input: 0 },
            7 => Effect::Affine { warp: Warp::IDENTITY, nearest: false, hard: false, input: BRUSH.0 },
            8 => Effect::Affine { warp: Warp::IDENTITY, nearest: true, hard: true, input: BRUSH.0 },
            9 => Effect::Tone { tone: Tone::Invert, input: BRUSH.0 },
            10 => Effect::Arithmetic { coefficients: [Real::ONE; 4], inputs: [BRUSH.0; 2] },
            11 => Effect::Arithmetic { coefficients: [Real::ONE; 4], inputs: [BRUSH.0, 0] },
            12 => Effect::Blend { mode: Blend::MULTIPLY, inputs: [BRUSH.0; 2] },
            13 => Effect::Blend { mode: Blend::MULTIPLY, inputs: [BRUSH.0, 0] },
            14 => Effect::Transfer { transfer: Transfer::Linear([Line::IDENTITY; 4]), input: BRUSH.0 },
            15 => Effect::Transfer { transfer: Transfer::Linear([Line::IDENTITY; 4]), input: 0 },
            16 => Effect::Spread { spread: Spread::Border([Extend::Mirror; 2]), input: BRUSH.0 },
            17 => Effect::Spread { spread: Spread::Tile([0, 0, 2, 2]), input: 0 },
            18 => Effect::Neighbor { neighborhood: Neighborhood::Convolve(Convolve::IDENTITY), input: BRUSH.0 },
            19 => Effect::Neighbor { neighborhood: Neighborhood::Convolve(Convolve::IDENTITY), input: 0 },
            20 => Effect::Scale { scaling: Scaling::IDENTITY, nearest: false, hard: false, input: BRUSH.0 },
            21 => Effect::Atlas { area: [0, 0, 2, 2], input: BRUSH.0 },
            22 => Effect::Atlas { area: [0, 0, 2, 2], input: 0 },
            23 => Effect::Noise(Turbulence { size: [4, 4], frequency: [Real::of(0.25); 2], ..Turbulence::DEFAULT }),
            _ => Effect::Noise(Turbulence::DEFAULT),
        });
        let offset = if shifted { RECT } else { NONE };
        let image = (TARGET, OUTPUT, offset, NONE, EnumNumber(0), EnumNumber(composite));
        let drawn = !begun || (composite == 0 && ![2, 5, 6, 8, 11, 13, 15, 17, 19, 22, 24].contains(&kind));
        prop_assert_eq!(draw_image(painter(&mut held, &mut memory), image).is_ok(), drawn);
        prop_assert_eq!(held.target.queue.pending(), begun && drawn);
    }
}
