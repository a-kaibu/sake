//! エフェクトの作り方と値と出力の性質。

use proptest::prelude::*;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_vector::effect::Recolor;

use sake_vector::effect::transfer::{Curve, Line, Steps};
use sake_vector::effect::spread::Edge;
use sake_vector::effect::noise::Turbulence;
use sake_vector::effect::neighborhood::{Convolve, Neighborhood};
use super::classes::*;
use super::*;
use crate::tests::put;

const DATA: Va = Va::new(0x100);
const OUT: Va = Va::new(0x200);

/// 番地 1 はエフェクト、2 はその出力のポインタになる番地。
struct World {
    effect: Effect,
    shown: bool,
    refs: u32,
}

impl Effects for World {
    fn effect(&mut self, at: u32) -> Option<&mut Effect> {
        (at == 1).then_some(&mut self.effect)
    }

    fn flooded(&mut self, at: u32) -> bool {
        self.shown && at == 2 && matches!(self.effect, Effect::Flood(_))
    }
}

impl References for World {
    fn add_ref(&mut self, _at: u32) -> Result<u32, Halt> {
        self.refs = self.refs.wrapping_add(1);
        Ok(self.refs)
    }
}

impl Faces for World {
    fn class(&self, at: u32) -> Option<Class> {
        (at == 1).then_some(Class::Effect)
    }

    fn face(&self, _at: u32, face: Face) -> Option<u32> {
        (self.shown && face == Face::Output).then_some(2)
    }
}

/// 色を変えない行列のエフェクト。
fn bound(input: u32) -> Effect {
    Effect::ColorMatrix { matrix: Recolor::IDENTITY, input }
}

proptest! {
    #[test]
    fn effects_start_with_their_defaults(clsid in any::<[u8; 16]>()) {
        let known = [FLOOD.to_le_bytes(), COLOR_MATRIX.to_le_bytes(), COMPOSITE.to_le_bytes(), CROP.to_le_bytes(), AFFINE.to_le_bytes(), ARITHMETIC.to_le_bytes(), SATURATION.to_le_bytes(), OPACITY.to_le_bytes(), INVERT.to_le_bytes(), GRAYSCALE.to_le_bytes(), HUE.to_le_bytes(), BLEND.to_le_bytes(), LINEAR.to_le_bytes(), GAMMA.to_le_bytes(), DISCRETE.to_le_bytes(), PREMULTIPLY.to_le_bytes(), UNPREMULTIPLY.to_le_bytes(), TILE.to_le_bytes(), BORDER.to_le_bytes(), MORPHOLOGY.to_le_bytes(), CONVOLVE.to_le_bytes(), SCALE.to_le_bytes(), ATLAS.to_le_bytes(), TURBULENCE.to_le_bytes()];
        prop_assert_eq!(Effect::of(clsid).is_some(), known.contains(&clsid));
        let whole = [i32::MIN, i32::MIN, i32::MAX, i32::MAX];
        let defaults = [Effect::Flood([Real::ZERO, Real::ZERO, Real::ZERO, Real::ONE]), bound(0), Effect::Composite { mode: Composite::Over, inputs: [0; 2] }, Effect::Crop { area: whole, hard: false, input: 0 }, Effect::Affine { warp: Warp::IDENTITY, nearest: false, hard: false, input: 0 }, Effect::Arithmetic { coefficients: [Real::ONE, Real::ZERO, Real::ZERO, Real::ZERO], inputs: [0; 2] }, Effect::Tone { tone: Tone::Saturation(Real::HALF), input: 0 }, Effect::Tone { tone: Tone::Opacity(Real::ONE), input: 0 }, Effect::Tone { tone: Tone::Invert, input: 0 }, Effect::Tone { tone: Tone::Grayscale, input: 0 }, Effect::Tone { tone: Tone::Hue(Real::ZERO), input: 0 }, Effect::Blend { mode: Blend::MULTIPLY, inputs: [0; 2] }, Effect::Transfer { transfer: Transfer::Linear([Line::IDENTITY; 4]), input: 0 }, Effect::Transfer { transfer: Transfer::Gamma([Curve::IDENTITY; 4]), input: 0 }, Effect::Transfer { transfer: Transfer::Discrete([Steps::DEFAULT; 4]), input: 0 }, Effect::Tone { tone: Tone::Premultiply, input: 0 }, Effect::Tone { tone: Tone::Unpremultiply, input: 0 }, Effect::Spread { spread: Spread::Tile([0, 0, 100, 100]), input: 0 }, Effect::Spread { spread: Spread::Border([Edge::Clamp; 2]), input: 0 }, Effect::Neighbor { neighborhood: Neighborhood::Morphology { dilate: false, size: [1, 1] }, input: 0 }, Effect::Neighbor { neighborhood: Neighborhood::Convolve(Convolve::IDENTITY), input: 0 }, Effect::Scale { scaling: Scaling::IDENTITY, nearest: false, hard: false, input: 0 }, Effect::Atlas { area: [0, 0, i32::MAX, i32::MAX], input: 0 }, Effect::Noise(Turbulence::DEFAULT)];
        prop_assert_eq!(known.map(Effect::of), defaults.map(Some));
    }

    #[test]
    fn only_bound_effects_hold_inputs(first in any::<u32>(), second in any::<u32>()) {
        prop_assert_eq!(bound(first).inputs(), (first, 0));
        prop_assert_eq!(Effect::Crop { area: [0; 4], hard: false, input: first }.inputs(), (first, 0));
        prop_assert_eq!(Effect::Affine { warp: Warp::IDENTITY, nearest: false, hard: false, input: first }.inputs(), (first, 0));
        prop_assert_eq!(Effect::Composite { mode: Composite::Xor, inputs: [first, second] }.inputs(), (first, second));
        prop_assert_eq!(Effect::Scale { scaling: Scaling::IDENTITY, nearest: false, hard: false, input: first }.inputs(), (first, 0));
        prop_assert_eq!(Effect::Atlas { area: [0; 4], input: second }.inputs(), (second, 0));
        prop_assert_eq!(Effect::Flood([Real::ONE; 4]).inputs(), (0, 0));
        prop_assert_eq!(Effect::Noise(Turbulence::DEFAULT).inputs(), (0, 0));
    }

    #[test]
    fn each_effect_has_its_own_inputs(index in 0u32..4, held in 1u32..100) {
        let effects = [(bound(0), 1), (Effect::Crop { area: [0; 4], hard: false, input: 0 }, 1), (Effect::Affine { warp: Warp::IDENTITY, nearest: false, hard: false, input: 0 }, 1), (Effect::Composite { mode: Composite::Over, inputs: [0; 2] }, 2), (Effect::Flood([Real::ONE; 4]), 0), (Effect::Scale { scaling: Scaling::IDENTITY, nearest: false, hard: false, input: 0 }, 1), (Effect::Atlas { area: [0; 4], input: 0 }, 1), (Effect::Noise(Turbulence::DEFAULT), 0)];
        for (mut effect, count) in effects {
            let slotted = effect.slot(index).map(|slot| *slot = held).is_some();
            prop_assert_eq!(slotted, index < count);
            let mut inputs = [0; 2];
            if let Some(input) = usize::try_from(index).ok().and_then(|index| inputs.get_mut(index)).filter(|_| slotted) {
                *input = held;
            }
            prop_assert_eq!(effect.inputs(), (inputs[0], inputs[1]));
        }
    }

    #[test]
    fn scale_and_atlas_values_are_checked(number in 0u32..6, left in -2i16..3, nearest in any::<bool>()) {
        let mut memory: BTreeMap<u32, u8> = (0x100..0x150).map(|at| (at, 0)).collect();
        put(&mut memory, 0x100, &[number]);
        let fresh = Effect::Scale { scaling: Scaling::IDENTITY, nearest, hard: false, input: 7 };
        let mut world = World { effect: fresh, shown: false, refs: 0 };
        let tuning = Tuning { effects: &mut world, guest: Guest::sole(&mut memory) };
        let answer = set_value(tuning, (ComObject(1), Index(2), EnumNumber(0), DATA, Capacity(4)));
        prop_assert_eq!(answer.is_ok(), number < 2);
        let kept = Effect::Scale { scaling: Scaling::IDENTITY, nearest: if number < 2 { number == 0 } else { nearest }, hard: false, input: 7 };
        prop_assert_eq!(world.effect, kept);
        let area = [f32::from(left), 0.0, 4.0, 4.0].map(f32::to_bits);
        put(&mut memory, 0x100, &area);
        world.effect = Effect::Atlas { area: [0; 4], input: 7 };
        let tuning = Tuning { effects: &mut world, guest: Guest::sole(&mut memory) };
        let answer = set_value(tuning, (ComObject(1), Index(0), EnumNumber(0), DATA, Capacity(16)));
        prop_assert_eq!(answer.is_ok(), left >= 0);
    }

    #[test]
    fn noise_values_are_checked(index in 0u32..8, seed in any::<u32>()) {
        let mut memory: BTreeMap<u32, u8> = (0x100..0x150).map(|at| (at, 0)).collect();
        put(&mut memory, 0x100, &[seed]);
        let mut world = World { effect: Effect::Noise(Turbulence::DEFAULT), shown: false, refs: 0 };
        let tuning = Tuning { effects: &mut world, guest: Guest::sole(&mut memory) };
        let answer = set_value(tuning, (ComObject(1), Index(index), EnumNumber(0), DATA, Capacity(4)));
        let taken = match index {
            3 => true,
            4 => i32::try_from(seed).is_ok(),
            5 | 6 => seed < 2,
            _ => false,
        };
        prop_assert_eq!(answer.is_ok(), taken);
        if index == 4 && taken {
            prop_assert_eq!(world.effect, Effect::Noise(Turbulence { seed, ..Turbulence::DEFAULT }));
        }
    }

    #[test]
    fn composite_and_crop_values_are_checked(number in 0u32..16, size in prop::sample::select(vec![4u32, 16])) {
        let mut memory: BTreeMap<u32, u8> = (0x100..0x150).map(|at| (at, 0)).collect();
        put(&mut memory, 0x100, &[number]);
        let mut world = World { effect: Effect::Composite { mode: Composite::Over, inputs: [3, 4] }, shown: false, refs: 0 };
        let tuning = Tuning { effects: &mut world, guest: Guest::sole(&mut memory) };
        let answer = set_value(tuning, (ComObject(1), Index(0), EnumNumber(0), DATA, Capacity(size)));
        prop_assert_eq!(answer.is_ok(), size == 4 && number < 13);
        let mode = usize::try_from(number).ok().and_then(|number| Composite::ALL.get(number).copied()).filter(|_| size == 4);
        let kept = Effect::Composite { mode: mode.absent(Absent::PastEnd, Composite::Over), inputs: [3, 4] };
        prop_assert_eq!(world.effect, kept);
        put(&mut memory, 0x100, &[4.0f32.to_bits(), 3.0f32.to_bits(), 1.0f32.to_bits(), 0]);
        let mut world = World { effect: Effect::Crop { area: [0; 4], hard: false, input: 5 }, shown: false, refs: 0 };
        let tuning = Tuning { effects: &mut world, guest: Guest::sole(&mut memory) };
        let answer = set_value(tuning, (ComObject(1), Index(0), EnumNumber(0), DATA, Capacity(size)));
        prop_assert_eq!(answer.is_ok(), size == 16);
        let kept = Effect::Crop { area: if size == 16 { [4, 0, 16, 12] } else { [0; 4] }, hard: false, input: 5 };
        prop_assert_eq!(world.effect, kept);
    }

    #[test]
    fn values_are_checked_and_kept(index in 0u32..2, kind in 0u32..2, size in prop::sample::select(vec![4u32, 16, 80]), flood in any::<bool>()) {
        let mut world = World { effect: if flood { Effect::Flood([Real::ZERO; 4]) } else { bound(7) }, shown: false, refs: 0 };
        let mut memory: BTreeMap<u32, u8> = (0x100..0x150).map(|at| (at, 0)).collect();
        put(&mut memory, 0x100, &[0x3F00_0000; 20]);
        let tuning = Tuning { effects: &mut world, guest: Guest::sole(&mut memory) };
        let answer = set_value(tuning, (ComObject(1), Index(index), EnumNumber(kind), DATA, Capacity(size)));
        let fits = index == 0 && kind == 0 && size == if flood { 16 } else { 80 };
        prop_assert_eq!(answer.is_ok(), fits);
        let half = Real::HALF;
        let expected = match (flood, fits) {
            (true, true) => Effect::Flood([half; 4]),
            (false, true) => Effect::ColorMatrix { matrix: Recolor([[half; 4]; 5]), input: 7 },
            (true, false) => Effect::Flood([Real::ZERO; 4]),
            (false, false) => bound(7),
        };
        prop_assert_eq!(world.effect, expected);
    }

    #[test]
    fn the_output_is_one_pointer(shown in any::<bool>()) {
        let mut world = World { effect: bound(0), shown, refs: 0 };
        let mut memory: BTreeMap<u32, u8> = (0x200..0x204).map(|at| (at, 0)).collect();
        let given = GetOutput::start(Outputs { objects: &mut world, guest: Guest::sole(&mut memory) }, (ComObject(1), OUT));
        if shown {
            prop_assert_eq!(given, Ok(Step::Done(Answer::new(0))));
        } else {
            let asked = Showing { this: 1, class: Class::Effect, face: Face::Output };
            prop_assert_eq!(given, Ok(Step::Ask(asked, OUT)));
            let resumed = GetOutput::resume(Outputs { objects: &mut world, guest: Guest::sole(&mut memory) }, OUT, 2);
            prop_assert_eq!(resumed, Ok(Step::Done(Answer::new(0))));
        }
        prop_assert_eq!(world.refs, 1);
        let other = GetOutput::start(Outputs { objects: &mut world, guest: Guest::sole(&mut memory) }, (ComObject(3), OUT));
        prop_assert!(other.is_err());
    }

    #[test]
    fn affine_switches_are_checked(index in 0u32..4, value in 0u32..3) {
        let mut memory: BTreeMap<u32, u8> = (0x100..0x150).map(|at| (at, 0)).collect();
        put(&mut memory, 0x100, &[value]);
        let fresh = Effect::Affine { warp: Warp::IDENTITY, nearest: false, hard: false, input: 5 };
        let mut world = World { effect: fresh, shown: false, refs: 0 };
        let tuning = Tuning { effects: &mut world, guest: Guest::sole(&mut memory) };
        let answer = set_value(tuning, (ComObject(1), Index(index), EnumNumber(0), DATA, Capacity(4)));
        prop_assert_eq!(answer.is_ok(), index < 2 && value < 2);
        let nearest = index == 0 && value == 0;
        let hard = index == 1 && value == 1;
        prop_assert_eq!(world.effect, Effect::Affine { warp: Warp::IDENTITY, nearest, hard, input: 5 });
    }

    #[test]
    fn color_effect_values_are_checked(bits in any::<u32>(), index in 0u32..3) {
        let mut memory: BTreeMap<u32, u8> = (0x100..0x150).map(|at| (at, 0)).collect();
        put(&mut memory, 0x100, &[bits]);
        let fresh = Effect::Tone { tone: Tone::Saturation(Real::HALF), input: 5 };
        let mut world = World { effect: fresh, shown: false, refs: 0 };
        let tuning = Tuning { effects: &mut world, guest: Guest::sole(&mut memory) };
        let answer = set_value(tuning, (ComObject(1), Index(index), EnumNumber(0), DATA, Capacity(4)));
        let value = f32::from_bits(bits);
        let fits = index == 0 && (0.0..=1.0).contains(&value);
        prop_assert_eq!(answer.is_ok(), fits);
        prop_assert_eq!(world.effect, if fits { Effect::Tone { tone: Tone::Saturation(Real::from_bits(bits)), input: 5 } } else { fresh });
        let sum = Effect::Arithmetic { coefficients: [Real::ONE; 4], inputs: [3, 4] };
        let mut world = World { effect: sum, shown: false, refs: 0 };
        let tuning = Tuning { effects: &mut world, guest: Guest::sole(&mut memory) };
        let answer = set_value(tuning, (ComObject(1), Index(1), EnumNumber(0), DATA, Capacity(4)));
        prop_assert_eq!(answer.is_ok(), bits < 2);
        prop_assert_eq!(world.effect, sum);
    }

    #[test]
    fn tone_and_blend_values_are_checked(number in 0u32..40, degrees in -720.0f32..720.0) {
        let mut memory: BTreeMap<u32, u8> = (0x100..0x150).map(|at| (at, 0)).collect();
        put(&mut memory, 0x100, &[number]);
        let fresh = Effect::Blend { mode: Blend::MULTIPLY, inputs: [3, 4] };
        let mut world = World { effect: fresh, shown: false, refs: 0 };
        let tuning = Tuning { effects: &mut world, guest: Guest::sole(&mut memory) };
        let answer = set_value(tuning, (ComObject(1), Index(0), EnumNumber(0), DATA, Capacity(4)));
        prop_assert_eq!(answer.is_ok(), Blend::of(number).is_some());
        let kept = Effect::Blend { mode: Blend::of(number).absent(Absent::NotFound, Blend::MULTIPLY), inputs: [3, 4] };
        prop_assert_eq!(world.effect, kept);
        put(&mut memory, 0x100, &[degrees.to_bits()]);
        let fresh = Effect::Tone { tone: Tone::Hue(Real::ZERO), input: 5 };
        let mut world = World { effect: fresh, shown: false, refs: 0 };
        let tuning = Tuning { effects: &mut world, guest: Guest::sole(&mut memory) };
        let answer = set_value(tuning, (ComObject(1), Index(0), EnumNumber(0), DATA, Capacity(4)));
        let fits = (0.0..=360.0).contains(&degrees);
        prop_assert_eq!(answer.is_ok(), fits);
        let kept = if fits { Effect::Tone { tone: Tone::Hue(Real::of(degrees)), input: 5 } } else { fresh };
        prop_assert_eq!(world.effect, kept);
    }

    #[test]
    fn transfer_values_are_checked(index in 0u32..20, value in -2.0f32..2.0, size in prop::sample::select(vec![4u32, 6, 8, 40])) {
        let mut memory: BTreeMap<u32, u8> = (0x100..0x150).map(|at| (at, 0)).collect();
        put(&mut memory, 0x100, &[value.to_bits()]);
        let fresh = [Transfer::Linear([Line::IDENTITY; 4]), Transfer::Gamma([Curve::IDENTITY; 4]), Transfer::Discrete([Steps::DEFAULT; 4])];
        for transfer in fresh {
            let effect = Effect::Transfer { transfer, input: 5 };
            let mut world = World { effect, shown: false, refs: 0 };
            let tuning = Tuning { effects: &mut world, guest: Guest::sole(&mut memory) };
            let answer = set_value(tuning, (ComObject(1), Index(index), EnumNumber(0), DATA, Capacity(size)));
            let fits = match transfer {
                Transfer::Linear(_) => size == 4 && index < 12 && index % 3 != 2 && (index < 9 || value >= 0.0),
                Transfer::Gamma(_) => size == 4 && index < 16 && index % 4 != 3 && if index % 4 == 1 { value > 0.0 } else { index < 12 || value >= 0.0 },
                Transfer::Discrete(_) => index < 8 && index % 2 == 0 && (size == 4 || size == 8),
            };
            let switched = matches!(transfer, Transfer::Linear(_)) && size == 4 && index < 12 && index % 3 == 2 && value.to_bits() < 2;
            prop_assert_eq!(answer.is_ok(), fits || switched);
            if answer.is_err() {
                prop_assert_eq!(world.effect, effect);
            }
        }
    }

    #[test]
    fn spread_values_are_checked(mode in 0u32..5, index in 0u32..3, right in -2.0f32..4.0) {
        let mut memory: BTreeMap<u32, u8> = (0x100..0x150).map(|at| (at, 0)).collect();
        put(&mut memory, 0x100, &[mode]);
        let fresh = Effect::Spread { spread: Spread::Border([Edge::Clamp; 2]), input: 5 };
        let mut world = World { effect: fresh, shown: false, refs: 0 };
        let tuning = Tuning { effects: &mut world, guest: Guest::sole(&mut memory) };
        let answer = set_value(tuning, (ComObject(1), Index(index), EnumNumber(0), DATA, Capacity(4)));
        prop_assert_eq!(answer.is_ok(), index < 2 && mode < 3);
        put(&mut memory, 0x100, &[0, 0, right.to_bits(), 1.0f32.to_bits()]);
        let fresh = Effect::Spread { spread: Spread::Tile([0, 0, 100, 100]), input: 5 };
        let mut world = World { effect: fresh, shown: false, refs: 0 };
        let tuning = Tuning { effects: &mut world, guest: Guest::sole(&mut memory) };
        let answer = set_value(tuning, (ComObject(1), Index(0), EnumNumber(0), DATA, Capacity(16)));
        prop_assert_eq!(answer.is_ok(), right > 0.0 && right.fract() == 0.0);
    }

    #[test]
    fn neighbor_values_are_checked(index in 0u32..12, value in 0u32..120) {
        let mut memory: BTreeMap<u32, u8> = (0x100..0x150).map(|at| (at, 0)).collect();
        put(&mut memory, 0x100, &[value]);
        let morphology = Neighborhood::Morphology { dilate: false, size: [1, 1] };
        for neighborhood in [morphology, Neighborhood::Convolve(Convolve::IDENTITY)] {
            let effect = Effect::Neighbor { neighborhood, input: 5 };
            let mut world = World { effect, shown: false, refs: 0 };
            let tuning = Tuning { effects: &mut world, guest: Guest::sole(&mut memory) };
            let answer = set_value(tuning, (ComObject(1), Index(index), EnumNumber(0), DATA, Capacity(4)));
            let fits = if neighborhood == morphology {
                (index == 0 && value < 2) || ((index == 1 || index == 2) && (1..=100).contains(&value))
            } else {
                // 重みは 36 バイト。割る数は 0 でない数、足す数は 0、二つの指定は 0 か 1。
                (index == 5 && value != 0) || (index == 6 && value == 0) || ((index == 8 || index == 9) && value < 2)
            };
            prop_assert_eq!(answer.is_ok(), fits);
            if answer.is_err() {
                prop_assert_eq!(world.effect, effect);
            }
        }
    }
}
