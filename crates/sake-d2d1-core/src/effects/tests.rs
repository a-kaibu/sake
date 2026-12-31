//! エフェクトの作り方と値と出力の性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_vector::effect::Recolor;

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
        let known = [FLOOD.to_le_bytes(), COLOR_MATRIX.to_le_bytes()];
        prop_assert_eq!(Effect::of(clsid).is_some(), known.contains(&clsid));
        prop_assert_eq!(known.map(Effect::of), [Some(Effect::Flood([Real::ZERO, Real::ZERO, Real::ZERO, Real::ONE])), Some(bound(0))]);
    }

    #[test]
    fn only_bound_matrices_hold_an_input(input in any::<u32>()) {
        prop_assert_eq!(bound(input).input(), (input != 0).then_some(input));
        prop_assert_eq!(Effect::Flood([Real::ONE; 4]).input(), None);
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
}
