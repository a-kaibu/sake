use proptest::prelude::*;
use sake_winapi::args::{Bool32, ComObject, EnumNumber, Index, SingleBits};
use sake_winapi::guest::Va;
use sake_winapi::portable::{Portable as _, WordOut};
use sake_winapi::step::{Answer, Halt, Operation as _, Step};
use sake_winapi::word::Word;

use super::calls::{GetCollection, GetEffect, SetCollection, SetEffect, SetFamilyName, SetLocaleName, SetSize, SetWeight};
use super::super::range::TextRange;
use super::super::tests::{layouts, memory, one};
use super::{Plan, Touch, Touching, differences};
use crate::layout::grips::{Grip, gripped, released_grips};
use crate::strings::tests::word;

const OUT: u32 = 0x2000;
const RANGE: u32 = 0x2100;
const NAME: u32 = 0x2180;

fn range(first: u32, length: u32) -> TextRange {
    TextRange::from_slot(u64::from(length) << 32 | u64::from(first), Word::Narrow).unwrap()
}

fn out() -> WordOut {
    WordOut::from_slot(u64::from(OUT), Word::Narrow).unwrap()
}

/// 頼みを全て受けて、頼んだ参照と答えを返す。
fn asked(mut step: Result<Step<Touch, Plan>, Halt>, mut resume: impl FnMut(Plan) -> Result<Step<Touch, Plan>, Halt>) -> (Vec<Touch>, Result<Answer, Halt>) {
    let mut touches = Vec::new();
    loop {
        match step {
            Ok(Step::Ask(touch, plan)) => {
                touches.push(touch);
                step = resume(plan);
            }
            Ok(Step::Done(answer)) => return (touches, Ok(answer)),
            Err(halt) => return (touches, Err(halt)),
        }
    }
}

macro_rules! call {
    ($method:ty, $table:ident, $memory:ident, $args:expr) => {
        asked(Touching::<$method>::start(layouts(&mut $table, &mut $memory), $args), |plan| Touching::<$method>::resume(layouts(&mut $table, &mut $memory), plan, 0))
    };
}

#[test]
fn the_references_follow_the_styles() {
    let (mut table, mut memory) = (one(4), memory());
    let this = ComObject(1);
    let done = |value| Ok(Answer::new(value));
    assert_eq!(call!(SetCollection, table, memory, (this, ComObject(5), range(0, 2))), (vec![Touch::Hold(5)], done(0)));
    assert_eq!(call!(SetEffect, table, memory, (this, ComObject(70), range(0, 1))), (vec![Touch::Hold(5), Touch::AddRef(70)], done(0)));
    assert_eq!(call!(GetCollection, table, memory, (this, Index(0), out(), Va::new(RANGE))), (vec![Touch::Hold(5)], done(0)));
    assert_eq!((word(&mut memory, OUT), word(&mut memory, RANGE), word(&mut memory, RANGE + 4)), (5, 0, 1));
    assert_eq!(call!(GetEffect, table, memory, (this, Index(0), out(), Va::new(0))), (vec![Touch::AddRef(70)], done(0)));
    assert_eq!(call!(SetEffect, table, memory, (this, ComObject(0), range(0, 4))).0, vec![Touch::Let(5), Touch::Release(70)]);
    assert!(call!(SetCollection, table, memory, (this, ComObject(6), range(0, 1))).1.is_err());
    assert_eq!(call!(SetWeight, table, memory, (this, EnumNumber(0), range(0, 1))), (Vec::new(), done(0x8007_0057)));
    assert_eq!(call!(SetSize, table, memory, (this, SingleBits(0), range(0, 1))), (Vec::new(), done(0x8007_0057)));
}

#[test]
fn names_are_set_on_a_range() {
    let (mut table, mut memory) = (one(2), memory());
    for (at, byte) in (NAME..).zip([b'J', 0, b'A', 0, 0, 0]) {
        memory.insert(at, byte);
    }
    let this = ComObject(1);
    call!(SetFamilyName, table, memory, (this, Va::new(NAME), range(0, 1))).1.unwrap();
    call!(SetLocaleName, table, memory, (this, Va::new(NAME), range(0, 1))).1.unwrap();
    let style = table.0.styles.at(0).value;
    assert_eq!((style.family.as_slice(), style.locale.as_slice()), ([74, 65].as_slice(), [106, 97].as_slice()));
    assert_eq!(call!(SetLocaleName, table, memory, (this, Va::new(0), range(0, 1))).1, Ok(Answer::new(0x8007_0057)));
    assert_eq!(call!(SetWeight, table, memory, (ComObject(2), EnumNumber(1), range(0, 1))).0, Vec::new());
    assert_eq!(call!(SetSize, table, memory, (this, SingleBits(Bool32(1).0), range(0, 1))).1, Ok(Answer::new(0)));
}

proptest! {
    #[test]
    fn a_reference_is_held_for_each_span(effect in 0_u32..3, sign in 0_u32..3, length in 1_u32..5) {
        let (mut table, mut memory) = (one(8), memory());
        table.0.format.sign = sign;
        call!(SetEffect, table, memory, (ComObject(1), ComObject(effect), range(0, length))).1.unwrap();
        let spans = gripped(&table.0);
        prop_assert_eq!(spans.iter().filter(|grip| **grip == Grip::Guest(effect)).count(), usize::from(effect != 0));
        let released = released_grips(&table.0);
        prop_assert_eq!(released.len(), spans.len().saturating_add(usize::from(sign != 0)));
    }

    #[test]
    fn only_the_difference_is_asked(before in prop::collection::vec(0_u32..3, 0..4), after in prop::collection::vec(0_u32..3, 0..4)) {
        let grips = |objects: &[u32]| objects.iter().map(|object| Grip::Guest(*object)).collect::<Vec<_>>();
        let touches = differences(&grips(&before), &grips(&after));
        for object in 0..3 {
            let count = |objects: &[u32]| objects.iter().filter(|known| **known == object).count();
            let added = touches.iter().filter(|touch| **touch == Touch::AddRef(object)).count();
            let released = touches.iter().filter(|touch| **touch == Touch::Release(object)).count();
            prop_assert_eq!(added, count(&after).saturating_sub(count(&before)));
            prop_assert_eq!(released, count(&before).saturating_sub(count(&after)));
        }
    }
}
