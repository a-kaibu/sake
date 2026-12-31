use sake_winapi::encoding::Encoding;
use proptest::prelude::*;
use sake_winapi::alloc::SoleHeap;
use sake_winapi::args::Capacity;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::{ExplicitAccessAt, WordOut};
use sake_winapi::step::Answer;

use super::{NONE_MAPPED, set_entries_in_acl_a, set_entries_in_acl_w};
use crate::account::{Account, USER_NAME};
use crate::acl::{Plain, entries, verdict, Verdict};

const LIST: u32 = 0x100;
const SID: u32 = 0x400;
const NAME: u32 = 0x500;
const OUT: Va = Va::new(0x80);

/// 許しの項目を並びに置く。持ち主は SID か名前で指す。
fn placed(masks: &[(u32, bool)], wide: bool) -> SoleHeap {
    let mut heap = SoleHeap::new();
    let mut guest = heap.guest();
    guest.write(Va::new(SID), &Account::by_name(USER_NAME).unwrap().sid()).unwrap();
    guest.write(Va::new(NAME), &if wide { Encoding::Wide } else { Encoding::Ansi }.spelled(USER_NAME)).unwrap();
    let words: Vec<u32> = masks.iter().flat_map(|&(mask, named)| [mask, 1, 0, 0, 0, u32::from(named), 0, if named { NAME } else { SID }]).collect();
    guest.write_words(Va::new(LIST), &words).unwrap();
    heap
}

fn call(heap: &mut SoleHeap, count: usize, wide: bool) -> u32 {
    let args = (Capacity(u32::try_from(count).unwrap()), ExplicitAccessAt::narrow(Va::new(LIST)), Va::new(0), WordOut::narrow(OUT));
    let Answer { value, error, .. } = if wide { set_entries_in_acl_w(heap, args) } else { set_entries_in_acl_a(heap, args) }.unwrap();
    assert_eq!(error, None);
    value
}

fn given(heap: &mut SoleHeap) -> u32 {
    let [block] = heap.guest().words(OUT).unwrap();
    block
}

proptest! {
    /// 許した項目の一覧は正しく、頼んだ順に、どちらの形で指した持ち主も同じ SID で並ぶ。項目が無ければ一覧も無い。
    #[test]
    fn granted_entries_are_put_in_a_new_list(masks in prop::collection::vec((1u32.., any::<bool>()), 0..6), wide: bool) {
        let mut heap = placed(&masks, wide);
        prop_assert_eq!(call(&mut heap, masks.len(), wide), 0);
        let block = given(&mut heap);
        if masks.is_empty() {
            prop_assert_eq!(block, 0);
            return Ok(());
        }
        let size = heap.blocks.get(&block).copied().unwrap();
        let acl = heap.read(Va::new(block), size);
        prop_assert_eq!(verdict(&acl), Verdict::Valid);
        let sid = Account::by_name(USER_NAME).unwrap().sid();
        let expected: Vec<Vec<u8>> = masks.iter().map(|&(mask, _)| {
            let plain = Plain { kind: 0, flags: 0, mask };
            plain.ace(plain.flag_byte().unwrap(), &sid).unwrap()
        }).collect();
        prop_assert_eq!(entries(&acl).unwrap(), expected);
    }

    /// 知らない仕方と名前は受け取り先を NULL にして番号を返し、ブロックを残さない。
    #[test]
    fn bad_entries_leave_no_list(mode in 7u32.., known: bool, wide: bool) {
        let mut heap = placed(&[(1, true)], wide);
        if known {
            heap.guest().write(Va::new(NAME), &if wide { Encoding::Wide } else { Encoding::Ansi }.spelled("nobody at all")).unwrap();
        } else {
            heap.guest().write_words(Va::new(LIST + 4), &[mode]).unwrap();
        }
        let error = if known { NONE_MAPPED } else { WinError::INVALID_PARAMETER };
        prop_assert_eq!(call(&mut heap, 1, wide), error.number());
        prop_assert_eq!(given(&mut heap), 0);
        prop_assert!(heap.blocks.is_empty());
    }
}
