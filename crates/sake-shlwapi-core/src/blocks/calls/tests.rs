//! 共有のブロックと文字列の写しの性質。

use proptest::prelude::{ProptestConfig, any, prop_assert, prop_assert_eq, proptest};
use sake_ordered::BTreeMap;
use sake_winapi::args::{DataLength, Number};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Operation, Step};

use super::{AllocShared, FreeShared, HEAD, Owner, Sharing, StrDup, Wide, owner_of, sh_lock_shared, sh_unlock_shared};
use sake_winapi::portable::WordOut;
use crate::heap::Heap;
use crate::testing::{place, process, texts};

const PID: u32 = 7;
const BLOCK: u32 = 0x1_0000;

fn sharing<'a>(memory: &'a mut BTreeMap<u32, u8>, blocks: &'a mut BTreeMap<u32, Owner>) -> Sharing<'a> {
    Sharing { guest: Guest::new(memory, process()), blocks, pid: PID }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn only_this_process_and_none_are_answered(process: u32) {
        let expected = match process {
            0 => Some(Owner::Nowhere),
            PID => Some(Owner::Here),
            _ => None,
        };
        prop_assert_eq!(owner_of(process, PID), expected);
    }

    #[test]
    fn a_shared_block_is_locked_and_freed(data in proptest::collection::vec(any::<u8>(), 0..16)) {
        let mut memory = BTreeMap::new();
        let mut blocks = BTreeMap::new();
        place(&mut memory, Va::new(0x1000), &data);
        let size = DataLength(u32::try_from(data.len()).unwrap());
        let started = AllocShared::start(sharing(&mut memory, &mut blocks), (Va::new(0x1000), size, Number(PID)));
        let Ok(Step::Ask(Heap::Zeroed(whole), next)) = started else { panic!("確保を頼む") };
        prop_assert_eq!(whole, size.0.saturating_add(HEAD));
        place(&mut memory, Va::new(BLOCK), &vec![0; usize::try_from(whole).unwrap()]);
        let done = AllocShared::resume(sharing(&mut memory, &mut blocks), next, Some(BLOCK));
        prop_assert_eq!(done, Ok(Step::Done(Answer::new(BLOCK))));
        let place_of = BLOCK.saturating_add(HEAD);
        prop_assert_eq!(sh_lock_shared(sharing(&mut memory, &mut blocks), (Number(BLOCK), Number(PID))), Ok(Answer::new(place_of)));
        let copied = Guest::new(&mut memory, process()).read_vec(Va::new(place_of), data.len());
        prop_assert_eq!(copied, Ok(data));
        prop_assert!(sh_unlock_shared(sharing(&mut memory, &mut blocks), (Va::new(place_of),)).is_ok());
        let freeing = FreeShared::start(sharing(&mut memory, &mut blocks), (Number(BLOCK), Number(PID)));
        prop_assert_eq!(freeing, Ok(Step::Ask(Heap::Return(BLOCK), ())));
        prop_assert!(sh_lock_shared(sharing(&mut memory, &mut blocks), (Number(BLOCK), Number(PID))).is_err());
    }

    #[test]
    fn the_copy_ends_with_a_zero(text in "[a-z]{0,8}") {
        let mut memory = BTreeMap::new();
        let units: Vec<u16> = text.encode_utf16().collect();
        let bytes: Vec<u8> = units.iter().chain([&0]).flat_map(|unit| unit.to_le_bytes()).collect();
        place(&mut memory, Va::new(0x1000), &bytes);
        place(&mut memory, Va::new(0x2000), &[0; 4]);
        place(&mut memory, Va::new(BLOCK), &vec![0xCC; bytes.len()]);
        let started = StrDup::<Wide>::start(texts(&mut memory), (Va::new(0x1000), WordOut::narrow(Va::new(0x2000))));
        let Ok(Step::Ask(Heap::Block(size), next)) = started else { panic!("確保を頼む") };
        prop_assert_eq!(usize::try_from(size).unwrap(), bytes.len());
        let done = StrDup::<Wide>::resume(texts(&mut memory), next, Some(BLOCK));
        prop_assert_eq!(done, Ok(Step::Done(Answer::new(0))));
        let copied = Guest::new(&mut memory, process()).read_vec(Va::new(BLOCK), bytes.len());
        prop_assert_eq!(copied, Ok(bytes));
    }
}
