use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_vector::brush::Look;

use super::*;
use crate::bbrush::{BitmapBrush, Modes};
use crate::release::{Going, Lowered};

/// 番地 1 はブラシ、2 から 4 は装置 9 のビットマップ、5 は装置 8 のビットマップ。
struct World {
    brush: BitmapBrush,
    refs: BTreeMap<u32, u32>,
}

impl World {
    fn new() -> Self {
        let brush = BitmapBrush { look: Look::PLAIN, modes: Modes::PLAIN, bitmap: 0 };
        World { brush, refs: (2..=5).map(|at| (at, 1)).collect() }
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

impl Rebinding for World {
    fn owner(&self, at: u32) -> Option<u32> {
        (at == 1).then_some(9)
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
    assert_eq!(set(&mut world, 2), Ok(Step::Done(Answer::new(0))));
    assert_eq!(set(&mut world, 3), Ok(Step::Done(Answer::new(1))));
    assert_eq!(set(&mut world, 0), Ok(Step::Done(Answer::new(1))));
    assert_eq!(world.brush.bitmap, 0);
    assert!(set(&mut world, 5).is_err());
    assert!(set(&mut world, 7).is_err());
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
