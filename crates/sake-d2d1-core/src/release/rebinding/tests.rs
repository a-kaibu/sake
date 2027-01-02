use sake_vector::blit::Composite;
use crate::effects::{Effect, get_input, get_input_count, set_input_count};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_vector::brush::Look;
use sake_vector::effect::Recolor;
use sake_winapi::args::{Bool32, Capacity, Index};
use sake_winapi::guest::Va;
use sake_vector::real::Real;

use super::*;
use crate::bbrush::{BitmapBrush, Modes};
use crate::release::{Going, Lowered};

/// 番地 1 はブラシ、2 から 4 は装置 9 のビットマップ、5 は装置 8 のビットマップ。
struct World {
    brush: BitmapBrush,
    effect: Effect,
    refs: BTreeMap<u32, u32>,
}

impl World {
    fn new() -> Self {
        let brush = BitmapBrush { look: Look::PLAIN, modes: Modes::PLAIN, bitmap: 0, source: None };
        World { brush, effect: Effect::ColorMatrix { matrix: Recolor::IDENTITY, input: 0 }, refs: (2..=5).map(|at| (at, 1)).collect() }
    }
}

impl References for World {
    fn add_ref(&mut self, at: u32) -> Result<u32, Halt> {
        let refs = self.refs.get_mut(&at).ok_or_else(|| refused(D2d1Case::NotObject))?;
        *refs = refs.wrapping_add(1);
        Ok(*refs)
    }
}

impl Releasing for World {
    fn going(&self, at: u32) -> Option<Going> {
        self.refs.get(&at).map(|_| Going::default())
    }

    fn lower(&mut self, at: u32) -> Option<Lowered> {
        let refs = self.refs.get_mut(&at)?;
        *refs = refs.checked_sub(1)?;
        Some(if *refs == 0 { Lowered::Last(vec![at]) } else { Lowered::Left(*refs) })
    }

    fn shared(&self, _device: u32) -> bool {
        false
    }
}

impl BitmapBrushes for World {
    fn bitmap_brush_mut(&mut self, at: u32) -> Option<&mut BitmapBrush> {
        (at == 1).then_some(&mut self.brush)
    }
}

impl Effects for World {
    fn effect(&mut self, at: u32) -> Option<&mut Effect> {
        (at == 6).then_some(&mut self.effect)
    }

    fn flooded(&mut self, at: u32) -> bool {
        at == 7
    }
}

impl Rebinding for World {
    fn owner(&self, at: u32) -> Option<u32> {
        (at == 1 || at == 6 || at == 7).then_some(9)
    }

    fn bitmap_owner(&self, at: u32) -> Option<u32> {
        match at {
            2..=4 => Some(9),
            5 => Some(8),
            _ => None,
        }
    }
}

fn set(world: &mut World, held: u32) -> Cleaned {
    let mut memory = BTreeMap::new();
    SetBitmap::start(Swapping { objects: world, guest: Guest::sole(&mut memory) }, (ComObject(1), ComObject(held)))
}

#[test]
fn the_old_bitmap_is_returned() {
    let mut world = World::new();
    let answers = [2, 3, 0].map(|held| set(&mut world, held));
    assert_eq!(answers, [0, 1, 1].map(|left| Ok(Step::Done(Answer::new(left)))));
    assert_eq!(world.brush.bitmap, 0);
    assert_eq!([5, 7].map(|held| set(&mut world, held).is_err()), [true; 2]);
}

proptest! {
    /// 任意の順に替えても、参照を余分に持つのは最後のビットマップだけ。
    #[test]
    fn only_the_last_bitmap_is_held(sets in proptest::collection::vec(prop_oneof![Just(0u32), 2..5u32], 0..8)) {
        let mut world = World::new();
        for &held in &sets {
            set(&mut world, held).unwrap();
        }
        let last = sets.last().copied().unwrap_or(0);
        for (at, refs) in &world.refs {
            prop_assert_eq!(*refs, if *at == last { 2 } else { 1 });
        }
    }
}

proptest! {
    /// 任意の順に入力を替えても、参照を余分に持つのは最後の入力だけ。
    #[test]
    fn effect_inputs_are_held_once(sets in proptest::collection::vec(2..6u32, 0..8), index in 1u32..3) {
        let mut world = World::new();
        let mut memory = BTreeMap::new();
        let mut last = 0;
        for &held in &sets {
            let given = SetInput::start(Swapping { objects: &mut world, guest: Guest::sole(&mut memory) }, (ComObject(6), Index(0), ComObject(held), Bool32(1)));
            prop_assert_eq!(given.is_ok(), held != 5);
            if held != 5 {
                last = held;
            }
        }
        let beyond = SetInput::start(Swapping { objects: &mut world, guest: Guest::sole(&mut memory) }, (ComObject(6), Index(index), ComObject(2), Bool32(1)));
        prop_assert!(beyond.is_ok());
        for (at, refs) in &world.refs {
            prop_assert_eq!(*refs, if *at == last { 2 } else { 1 });
        }
    }

    /// NULL を置くと入力の参照を返す。
    #[test]
    fn a_null_input_lets_go(held in 2u32..5) {
        let mut world = World::new();
        let mut memory = BTreeMap::new();
        for next in [held, 0] {
            SetInput::start(Swapping { objects: &mut world, guest: Guest::sole(&mut memory) }, (ComObject(6), Index(0), ComObject(next), Bool32(1))).unwrap();
        }
        prop_assert!(world.refs.values().all(|refs| *refs == 1));
    }

    #[test]
    fn a_flood_goes_only_on_top(index in 0u32..3, composite in any::<bool>()) {
        let mut world = World::new();
        world.refs.insert(7, 1);
        if composite {
            world.effect = Effect::Composite { mode: Composite::SourceIn, inputs: [0; 2] };
        }
        let mut memory = BTreeMap::new();
        let given = SetInput::start(Swapping { objects: &mut world, guest: Guest::sole(&mut memory) }, (ComObject(6), Index(index), ComObject(7), Bool32(1)));
        prop_assert_eq!(given.is_ok(), index == u32::from(composite) && composite || index > u32::from(composite));
    }
}

proptest! {
    #[test]
    fn counts_follow_the_slots(index in 0u32..4) {
        let mut world = World::new();
        let mut memory = BTreeMap::new();
        for mut effect in [world.effect, Effect::Composite { mode: Composite::Xor, inputs: [0; 2] }, Effect::Flood([Real::ONE; 4])] {
            world.effect = effect;
            let count = get_input_count(Swapping { objects: &mut world, guest: Guest::sole(&mut memory) }, (ComObject(6),));
            prop_assert_eq!(count, Ok(Answer::new(effect.input_count())));
            prop_assert_eq!(effect.slot(index).is_some(), index < effect.input_count());
        }
    }

    #[test]
    fn only_the_current_count_is_kept(count in 0u32..8) {
        let mut world = World::new();
        let mut memory = BTreeMap::new();
        let mut set = |world: &mut World| set_input_count(Swapping { objects: world, guest: Guest::sole(&mut memory) }, (ComObject(6), Capacity(count)));
        prop_assert_eq!(set(&mut world), Ok(Answer::new(if count == 1 { 0 } else { 0x8007_0057 })));
        world.effect = Effect::Composite { mode: Composite::Xor, inputs: [0; 2] };
        prop_assert_eq!(set(&mut world).is_err(), count != 0 && count != 2);
    }

    #[test]
    fn the_input_is_given_with_a_reference(held in 2u32..5, index in 0u32..3) {
        let mut world = World::new();
        let mut memory: BTreeMap<u32, u8> = (0x100..0x104).map(|at| (at, 0)).collect();
        SetInput::start(Swapping { objects: &mut world, guest: Guest::sole(&mut memory) }, (ComObject(6), Index(0), ComObject(held), Bool32(1))).unwrap();
        get_input(Swapping { objects: &mut world, guest: Guest::sole(&mut memory) }, (ComObject(6), Index(index), Va::new(0x100))).unwrap();
        prop_assert_eq!(crate::tests::words(&mut memory, 0x100, 1), vec![if index == 0 { held } else { 0 }]);
        prop_assert_eq!(world.refs.get(&held).copied(), Some(if index == 0 { 3 } else { 2 }));
    }
}
