//! 確保と解放の性質。取ったブロックは一度だけ返せる。

use proptest::prelude::*;

use super::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_block_is_taken_and_freed_once(size: u32, block in 1_u32.., other in 1_u32..) {
        let mut blocks = BTreeSet::new();
        let ask = |taken| Ok(Step::Ask(Heap::Take(taken), Waiting::Taken));
        prop_assert_eq!(Alloc::start(State { running: false, blocks: &mut blocks }, (DataLength(size),)), Ok(Step::Done(Answer::new(0))));
        prop_assert_eq!(Alloc::start(State { running: true, blocks: &mut blocks }, (DataLength(size),)), ask(size));
        let failed = Alloc::resume(State { running: true, blocks: &mut blocks }, Waiting::Taken, Heaped::Block(None));
        prop_assert_eq!(failed, Ok(Step::Done(Answer::fail(WinError::NOT_ENOUGH_MEMORY, 0))));
        prop_assert!(blocks.is_empty());
        let taken = Alloc::resume(State { running: true, blocks: &mut blocks }, Waiting::Taken, Heaped::Block(Some(block)));
        prop_assert_eq!(taken, Ok(Step::Done(Answer::new(block))));
        prop_assert!(blocks.contains(&block));
        prop_assert_eq!(Alloc::resume(State { running: true, blocks: &mut blocks }, Waiting::Taken, Heaped::Freed(true)), Err(mismatched()));

        let start = |blocks: &mut BTreeSet<u32>, block: u32| Free::start(State { running: true, blocks }, (Va::new(block),));
        prop_assert_eq!(start(&mut blocks, 0), Ok(Step::Done(answer(Status::Ok))));
        if other != block {
            prop_assert_eq!(start(&mut blocks, other), Err(Halt::Refused(GdiplusCase::UnknownBlock.into())));
        }
        prop_assert_eq!(start(&mut blocks, block), Ok(Step::Ask(Heap::Free(block), Waiting::Freed(block))));
        let kept = Free::resume(State { running: true, blocks: &mut blocks }, Waiting::Freed(block), Heaped::Freed(false));
        prop_assert_eq!(kept, Err(mismatched()));
        prop_assert!(blocks.contains(&block));
        let freed = Free::resume(State { running: true, blocks: &mut blocks }, Waiting::Freed(block), Heaped::Freed(true));
        prop_assert_eq!(freed, Ok(Step::Done(answer(Status::Ok))));
        prop_assert!(blocks.is_empty());
        prop_assert_eq!(start(&mut blocks, block), Err(Halt::Refused(GdiplusCase::UnknownBlock.into())));
    }
}
