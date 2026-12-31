use proptest::prelude::*;

use super::*;

proptest! {
    #[test]
    fn command_lists_start_empty(address in any::<u32>()) {
        let mut world = world();
        prop_assert_eq!(kept(CreateCommandList::start(world.maker(), (TARGET, OUT))), Some(Kept::List));
        prop_assert!(CreateCommandList::start(world.maker(), (STOPS, OUT)).is_err());
        let Ok(Step::Ask(_, next)) = CreateCommandList::start(world.maker(), (TARGET, OUT)) else { return Err(TestCaseError::fail("頼まない")) };
        prop_assert_eq!(CreateCommandList::resume(world.maker(), next, address), Ok(Step::Done(Answer::new(0))));
    }
}
