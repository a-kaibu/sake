//! 問い合わせと条件と命令の列の性質の試験。

use std::rc::Rc;

use sake_winapi::args::Bool32;

use super::*;
use crate::object::commands::Command;
use crate::query::{Asked, Query};

/// 状態が持つ標本の取り方を一つ結んだ世界と、面 [`BOUND`] の隠れの条件。
fn predicated() -> (World, Id) {
    let mut world = World::new();
    let id = world.place(Kind::Child(Child::Query(Query::new(Asked { kind: 5, misc: 0 }))), BOUND);
    (world, id)
}

proptest! {
    #[test]
    fn begin_and_end_tell_the_context(_seed in any::<u8>()) {
        let (mut world, id) = predicated();
        let context = world.context;
        let mut memory = memory(0);
        let args = (ComObject(CONTEXT), ComObject(BOUND));
        let begun = Begin::start(world.view(&mut memory), args);
        let told = matches!(begun, Ok(Step::Ask(Rebinding { context: asked, ref commands, .. }, _)) if asked == context && matches!(commands.as_slice(), [Command::Begin(query)] if *query == id));
        prop_assert!(told);
        let ended = End::start(world.view(&mut memory), args);
        let told = matches!(ended, Ok(Step::Ask(Rebinding { ref commands, .. }, _)) if matches!(commands.as_slice(), [Command::End(_)]));
        prop_assert!(told);
    }

    #[test]
    fn a_predication_is_read_back(value in any::<u32>()) {
        let (mut world, id) = predicated();
        let mut bytes = memory(0);
        let set = SetPredication::start(world.view(&mut bytes), (ComObject(CONTEXT), ComObject(BOUND), Bool32(value)));
        let finished = matches!(set, Ok(Step::Done(_)));
        prop_assert!(finished);
        prop_assert_eq!(world.at(Slot::Condition), Some(id));
        let got = GetPredication::start(world.view(&mut bytes), (ComObject(CONTEXT), Va::new(OUT), Va::new(ROOM)));
        let asked = matches!(got, Ok(Step::Ask(Making { which: Which::Known(found), then: None, .. }, _)) if found == id);
        prop_assert!(asked);
    }

    #[test]
    fn a_command_list_runs_before_the_state_is_forgotten(slot in 0u32..16) {
        let mut world = World::new();
        let sampler = world.sampler(BOUND);
        let context = world.context;
        world.place(Kind::Child(Child::List(Rc::new(vec![Command::Begin(context)]))), OTHER);
        let mut bytes = memory(BOUND);
        prop_assert!(SetSamplers::<Pixel>::start(world.view(&mut bytes), one(slot)).is_ok());
        let args = (ComObject(CONTEXT), ComObject(OTHER), Bool32(0));
        let Ok(Step::Ask(first, next)) = ExecuteCommandList::start(world.view(&mut bytes), args) else {
            return Err(TestCaseError::fail("命令を出す"));
        };
        prop_assert_eq!(first.commands.len(), 1);
        prop_assert_eq!(world.at(Slot::Sampler(Stage::Pixel, slot)), Some(sampler));
        let Ok(Step::Ask(second, _)) = ExecuteCommandList::resume(world.view(&mut bytes), next, ()) else {
            return Err(TestCaseError::fail("状態を手放す"));
        };
        prop_assert!(second.released.contains(&sampler) && second.commands.is_empty());
        prop_assert_eq!(world.at(Slot::Sampler(Stage::Pixel, slot)), None);
    }
}
