use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;
use crate::paints::tests::{BRUSH, TARGET, World, painter, world};
use crate::tests::{object_table, returned};

/// 頼みの名前。呼び出しは表の番号。
fn asked(step: &Step<Laying, Waiting>) -> u32 {
    match step {
        Step::Ask(Laying::Call(invoke), _) => invoke.target.wrapping_sub(0x1000),
        Step::Ask(Laying::CreateFactory(_), _) => 100,
        Step::Ask(Laying::Renderer { .. }, _) => 101,
        Step::Ask(Laying::Drop(_), _) => 102,
        Step::Done(_) => 103,
    }
}

/// 頼みの戻りを順に返して、頼んだものの並びを出す。
fn drive(world: &mut World, space: &mut BTreeMap<u32, u8>, mut step: Step<Laying, Waiting>, returns: &[(u32, &[&[u32]])]) -> Vec<u32> {
    let mut all = vec![asked(&step)];
    for &(value, blocks) in returns {
        let Step::Ask(_, next) = step else { panic!("{step:?}") };
        step = DrawText::resume(painter(world, space), next, returned(value, blocks)).unwrap();
        all.push(asked(&step));
    }
    all
}

#[test]
fn a_layout_is_drawn_by_our_renderer() {
    let (mut world, mut space) = world(true);
    object_table(&mut space, 0x500, 64);
    let args = (TARGET, SingleBits(0), SingleBits(0), ComObject(0x200), BRUSH, EnumNumber(0));
    let start = DrawTextLayout::start(painter(&mut world, &mut space), args).unwrap();
    let returns: [(u32, &[&[u32]]); 3] = [(0x200, &[]), (0, &[]), (0, &[])];
    assert_eq!(drive(&mut world, &mut space, start, &returns), [101, 58, 102, 103]);
}

#[test]
fn text_makes_a_layout_then_releases_it() {
    let (mut world, mut space) = world(true);
    object_table(&mut space, 0x500, 64);
    let args = (TARGET, Va::new(0x400), DataLength(1), ComObject(5), Va::new(0x400), BRUSH, EnumNumber(0), EnumNumber(0));
    let start = DrawText::start(painter(&mut world, &mut space), args).unwrap();
    let returns: [(u32, &[&[u32]]); 7] = [(0, &[&[0], &[0x200]]), (0, &[&[0x200]]), (0x200, &[]), (0, &[]), (0, &[]), (0, &[]), (0, &[])];
    assert_eq!(drive(&mut world, &mut space, start, &returns), [100, 18, 101, 58, 102, 2, 2, 103]);
}

proptest! {
    #[test]
    fn nothing_is_drawn_outside_a_frame(options in 0_u32..4) {
        let (mut world, mut space) = world(false);
        object_table(&mut space, 0x500, 64);
        let args = (TARGET, SingleBits(0), SingleBits(0), ComObject(0x200), BRUSH, EnumNumber(options));
        let step = DrawTextLayout::start(painter(&mut world, &mut space), args).unwrap();
        prop_assert_eq!(step, Step::Done(Answer::new(0)));
    }
}
