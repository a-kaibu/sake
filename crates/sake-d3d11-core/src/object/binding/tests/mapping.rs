//! 写しの方法の性質の試験。

use sake_winapi::args::{Bool32, ComObject, Flags, Index, ValueType};
use sake_winapi::step::Answer;

use super::*;
use crate::describe::plane;

/// 番地を持つ DYNAMIC のバッファの中身の番地。
const MEMORY: u32 = 0x7000;

/// 面 [`BOUND`] に、番地 [`MEMORY`] の 16 バイトの DYNAMIC の定数バッファを持つ世界。
fn dynamic() -> (World, Id) {
    let mut world = World::new();
    let described: Resource<()> = buffer([16, 2, 4, 0x1_0000, 0, 0]).expect("バッファ");
    let id = world.place(Kind::Child(Child::Resource(Box::new(described.holding(Memory::Guest(Va::new(MEMORY)))))), BOUND);
    (world, id)
}

/// 面 [`OTHER`] に遅延コンテキストを置く。
fn deferred(world: &mut World) -> Id {
    let device = world.objects.above(world.context, |kind| matches!(kind, Kind::Device(_))).expect("装置");
    let id = world.objects.place(Kind::Child(Child::Deferred(Box::default())), vec![device], Vec::new()).expect("遅延コンテキスト");
    world.objects.show(id, Face::Main, OTHER).expect("面");
    id
}

proptest! {
    #[test]
    fn a_dynamic_buffer_is_mapped(flags in 1u32..8) {
        let (mut world, _) = dynamic();
        let mut bytes = memory(0);
        let args = (ComObject(CONTEXT), ComObject(BOUND), Index(0), ValueType(4), Flags(0), Va::new(OUT));
        let done = matches!(Map::start(world.view(&mut bytes), args), Ok(Step::Done(answer)) if answer == Answer::new(0));
        prop_assert!(done);
        prop_assert_eq!(words(&bytes).first().copied(), Some(MEMORY));
        let unmapped = matches!(Unmap::start(world.view(&mut bytes), (ComObject(CONTEXT), ComObject(BOUND), Index(0))), Ok(Step::Done(_)));
        prop_assert!(unmapped);
        let refused = matches!(Map::start(world.view(&mut bytes), (ComObject(CONTEXT), ComObject(BOUND), Index(0), ValueType(4), Flags(flags), Va::new(OUT))), Ok(Step::Done(answer)) if answer == Answer::new(0x8007_0057));
        prop_assert!(refused);
        let ten = (ComObject(BOUND), ValueType(4), Flags(0), Va::new(OUT));
        prop_assert!(MapBuffer10::start(world.view(&mut bytes), ten).is_ok());
        let sub = (ComObject(BOUND), Index(0), ValueType(4), Flags(0), Va::new(OUT));
        prop_assert!(MapLine10::start(world.view(&mut bytes), sub).is_ok());
        prop_assert!(MapPlane10::start(world.view(&mut bytes), sub).is_ok());
        prop_assert!(MapVolume10::start(world.view(&mut bytes), sub).is_ok());
        prop_assert!(UnmapBuffer10::start(world.view(&mut bytes), (ComObject(BOUND),)).is_ok());
        prop_assert!(UnmapTexture10::start(world.view(&mut bytes), (ComObject(BOUND), Index(0))).is_ok());
    }

    #[test]
    fn a_finished_list_returns_the_regions(value in any::<u8>()) {
        let (mut world, resource) = dynamic();
        let context = deferred(&mut world);
        let mut bytes = memory(0);
        for at in 0..16u32 {
            bytes.insert(MEMORY.saturating_add(at), value);
        }
        let args = (ComObject(OTHER), ComObject(BOUND), Index(0), ValueType(4), Flags(0), Va::new(OUT));
        let Ok(Step::Ask(Reserving(16), next)) = Map::start(world.view(&mut bytes), args) else {
            return Err(TestCaseError::fail("区画を頼まない"));
        };
        prop_assert!(Map::resume(world.view(&mut bytes), next, MEMORY).is_ok());
        let finish = (ComObject(OTHER), Bool32(0), Va::new(OUT));
        let Ok(Step::Ask(Sealing::Free(regions), next)) = FinishCommandList::start(world.view(&mut bytes), finish) else {
            return Err(TestCaseError::fail("区画を返さない"));
        };
        prop_assert_eq!(regions, vec![Va::new(MEMORY)]);
        let Ok(Step::Ask(Sealing::Show(made), next)) = FinishCommandList::resume(world.view(&mut bytes), next, 0) else {
            return Err(TestCaseError::fail("列を作らない"));
        };
        let Which::New { kind, .. } = made.which else {
            return Err(TestCaseError::fail("新しい列でない"));
        };
        let written = matches!(*kind, Kind::Child(Child::List(ref commands)) if matches!(commands.as_slice(), [Command::Write { to, bytes, .. }] if *to == resource && *bytes == vec![value; 16]));
        prop_assert!(written);
        let Ok(Step::Ask(Sealing::Drop(dropped), next)) = FinishCommandList::resume(world.view(&mut bytes), next, 0x8000) else {
            return Err(TestCaseError::fail("状態を手放さない"));
        };
        prop_assert!(dropped.is_empty());
        let done = matches!(FinishCommandList::resume(world.view(&mut bytes), next, 0), Ok(Step::Done(_)));
        prop_assert!(done);
        prop_assert!(Unmap::start(world.view(&mut bytes), (ComObject(OTHER), ComObject(BOUND), Index(0))).is_ok());
        prop_assert!(world.objects.get(context).is_some());
    }

    #[test]
    fn a_surface_is_described_and_mapped(flags in 1u32..2) {
        let mut world = World::new();
        let described: Resource<()> = plane([4, 4, 1, 1, 28, 1, 0, 3, 0, 0x3_0000, 0]).expect("面");
        world.place(Kind::Child(Child::Resource(Box::new(described.holding(Memory::Guest(Va::new(MEMORY)))))), BOUND);
        let mut bytes = memory(0);
        prop_assert!(DescribeSurface::start(world.view(&mut bytes), (ComObject(BOUND), Va::new(OUT))).is_ok());
        prop_assert_eq!(words(&bytes).first().copied(), Some(4));
        let mapped = matches!(MapSurface::start(world.view(&mut bytes), (ComObject(BOUND), Va::new(OUT), Flags(flags))), Ok(Step::Done(answer)) if answer == Answer::new(0));
        prop_assert!(mapped);
        prop_assert!(UnmapSurface::start(world.view(&mut bytes), (ComObject(BOUND),)).is_ok());
    }
}
