//! 状態のブロックを、装置とインデックスのバッファを持つ小さな表で動かす。

use proptest::prelude::*;
use sake_winapi::args::{ComObject, ValueType};
use sake_winapi::step::{Operation, Step};

use super::*;
use crate::common::table::Object;
use crate::d3d9::making::Creating;
use crate::d3d9::state::Key;
use crate::d3d9::world::{AT, DEVICE, World, answer};

const BUFFER: u32 = 2;
const BLOCK: u32 = 3;

fn bound(world: &World) -> Option<u32> {
    device(&world.objects, DEVICE).ok().and_then(|found| found.state.bound(Key::Indices))
}

fn pins(world: &World) -> Option<u32> {
    world.objects.get(&BUFFER).map(|object| object.pins)
}

/// 作る頼みの物を表に置く。
fn adopt(world: &mut World, step: Result<Step<NewChild, Va>, Halt>) {
    let Ok(Step::Ask(made, _)) = step else { panic!("作る頼み") };
    let kind = made.kind.ready();
    world.objects.insert(BLOCK, Object::new(1, kind.owner(), kind));
}

fn done(value: u32) -> Result<(u32, Cleanup<Va>), Halt> {
    Ok((value, Cleanup::default()))
}

#[test]
fn a_recorded_block_applies_what_was_set() {
    let mut world = World::indexed(BUFFER);
    let device = ComObject(DEVICE);
    assert_eq!(begin_state_block(world.lent(), (device,)), answer(D3D_OK));
    assert_eq!(begin_state_block(world.lent(), (device,)), answer(INVALIDCALL));
    assert_eq!(set_value(&mut world.objects, DEVICE, Key::Indices, BUFFER.into()), Ok(Cleanup::default()));
    assert_eq!(bound(&world), None);
    let step = Creating::<EndStateBlock>::start(world.lent(), (device, Va::new(AT)));
    adopt(&mut world, step);
    assert!(matches!(Creating::<EndStateBlock>::start(world.lent(), (device, Va::new(AT))), Ok(Step::Done(found)) if found == Answer::new(INVALIDCALL)));
    assert_eq!(Apply::run(world.lent(), (ComObject(BLOCK),)), done(D3D_OK));
    assert_eq!((bound(&world), pins(&world)), (Some(BUFFER), Some(2)));
}

#[test]
fn a_block_holds_what_it_remembers() {
    let mut world = World::indexed(BUFFER);
    let device = ComObject(DEVICE);
    assert_eq!(set_value(&mut world.objects, DEVICE, Key::Indices, BUFFER.into()), Ok(Cleanup::default()));
    let step = Creating::<CreateStateBlock>::start(world.lent(), (device, ValueType(1), Va::new(AT)));
    adopt(&mut world, step);
    assert_eq!(pins(&world), Some(2));
    assert_eq!(set_value(&mut world.objects, DEVICE, Key::Indices, 0.into()), Ok(Cleanup::default()));
    assert_eq!(Capture::run(world.lent(), (ComObject(BLOCK),)), done(D3D_OK));
    assert_eq!(pins(&world), Some(0));
    assert_eq!(Capture::run(world.lent(), (ComObject(BUFFER),)), Err(refused(D3d9Case::NotStateBlock)));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn only_listed_kinds_make_blocks(number in 0u32..8) {
        let mut world = World::indexed(BUFFER);
        world.put(AT, &[7]);
        let step = Creating::<CreateStateBlock>::start(world.lent(), (ComObject(DEVICE), ValueType(number), Va::new(AT)));
        match number {
            0..INVALID_KIND => prop_assert!(matches!(step, Ok(Step::Ask(..)))),
            INVALID_KIND => prop_assert!(matches!(step, Ok(Step::Done(found)) if found == Answer::new(INVALIDCALL))),
            _ => prop_assert!(matches!(step, Err(halt) if halt == refused(D3d9Case::BlockType))),
        }
        prop_assert_eq!(world.word(AT), if number == INVALID_KIND { 0 } else { 7 });
    }
}
