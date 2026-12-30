use proptest::prelude::*;
use sake_cng_core::storage::SUCCESS;
use sake_winapi::alloc::{Heap, Heaped};
use sake_winapi::args::{Flags, FromArg};
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Operation, Step};

use super::{EnumAlgorithms, EnumStorageProviders, FreeBuffer};
use crate::ncrypt::fixture::{INPUT, OUT, OUTPUT, World, refused};

proptest! {
    /// 並びはヒープの大きさを頼み、返ったブロックの番地を書く。返せない番地は断る。
    #[test]
    fn a_listing_is_published_into_the_heap(algorithms in any::<bool>()) {
        let mut world = World::new();
        let provider = world.provider();
        let out = WordOut::from_arg(OUTPUT);
        let count = Va::new(OUT);
        let flow = if algorithms {
            EnumAlgorithms::start(world.view(), (provider, Flags(0), count, out, Flags(0))).unwrap()
        } else {
            EnumStorageProviders::start(world.view(), (count, out, Flags(0))).unwrap()
        };
        let Step::Ask(Heap::Take(size), next) = flow else { return Err(TestCaseError::fail("heap")) };
        prop_assert!(size > 0 && size < 0x800);
        let reply = Heaped::Block(Some(INPUT));
        let done = if algorithms { EnumAlgorithms::resume(world.view(), next, reply) } else { EnumStorageProviders::resume(world.view(), next, reply) };
        let Step::Done(answer) = done.unwrap() else { return Err(TestCaseError::fail("done")) };
        prop_assert_eq!(answer.value, SUCCESS);
        prop_assert_eq!(world.word(OUTPUT), INPUT);
        prop_assert!(world.word(OUT) > 0);
        let Step::Ask(Heap::Free(block), next) = FreeBuffer::start(world.view(), (Va::new(INPUT),)).unwrap() else { return Err(TestCaseError::fail("free")) };
        prop_assert_eq!(block, INPUT);
        let failed = FreeBuffer::resume(world.view(), next, Heaped::Freed(false));
        prop_assert!(refused(&failed));
    }
}
