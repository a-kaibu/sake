//! LSA の名前を引く答えの性質。

use proptest::prelude::*;
use sake_winapi::alloc::SoleHeap;
use sake_winapi::guest::Va;

use super::*;
use crate::lsa::Policies;
use crate::lsa::call::INVALID_HANDLE;
use crate::privilege::number;

const OUT: Va = Va::new(0x100);
const VALUE: Va = Va::new(0x80);

/// 番地 `at` の `LSA_UNICODE_STRING` の文字。入れ物の大きさは終わりの 0 を含む。
fn text(heap: &mut SoleHeap, at: u32) -> Vec<u16> {
    let [lengths, place] = heap.guest().words(Va::new(at)).unwrap();
    let [low, high, room_low, room_high] = lengths.to_le_bytes();
    let (length, room) = (u16::from_le_bytes([low, high]), u16::from_le_bytes([room_low, room_high]));
    assert_eq!(room, length.saturating_add(2));
    let units = heap.guest().wide_string(Va::new(place), 256).unwrap().unwrap();
    assert_eq!(units.len().saturating_mul(2), usize::from(length));
    units
}

proptest! {
    /// 名前引きの権利があるときだけ、番号の特権の名前が引ける。
    #[test]
    fn a_privilege_is_named_only_with_the_lookup_right(access in any::<u32>(), luid in prop_oneof![0..48_u64, any::<u64>()]) {
        match privilege_name(Access(access), luid) {
            Ok(name) => {
                prop_assert!(access & 0x800 != 0);
                let units: Vec<u16> = name.encode_utf16().collect();
                prop_assert_eq!(number(&units).map(u64::from), Some(luid));
            }
            Err(INVALID_SERVER_STATE) => prop_assert!(access & 0x800 == 0),
            Err(status) => {
                prop_assert_eq!(status, NO_SUCH_PRIVILEGE);
                prop_assert!(access & 0x800 != 0 && !(2..=36).contains(&luid));
            }
        }
    }

    /// 引けた名前だけがブロックになり、引けなければ NULL と NTSTATUS を渡す。ブロックの番地の先には、長さの分の文字と 0 がある。
    #[test]
    fn a_looked_up_name_is_handed_out(access: u32, luid in 0u32..40, high in 0u32..2) {
        let mut heap = SoleHeap::new();
        heap.guest().write_words(VALUE, &[luid, high]).unwrap();
        let mut policies = Policies::default();
        let handle = policies.open(Access(access)).unwrap();
        let mut start = |handle| LookupPrivilegeName::start(Lsa { policies: &policies, guest: heap.guest() }, (Handle(handle), Ptr::new(u64::from(VALUE.get())), WordOut::narrow(OUT)));
        prop_assert_eq!(start(0), Ok(Step::Done(Answer::new(INVALID_HANDLE))));
        let started = start(handle).unwrap();
        let luid = u64::from(high).checked_mul(1 << 32).and_then(|high| high.checked_add(u64::from(luid))).unwrap();
        match privilege_name(Access(access), luid) {
            Err(status) => {
                prop_assert_eq!(started, Step::Done(Answer::new(status)));
                prop_assert_eq!(heap.guest().words(OUT), Ok([0]));
            }
            Ok(name) => {
                let Step::Ask(Allocate(sizes), next) = started else { return Err(TestCaseError::fail("名前を渡さない")) };
                prop_assert_eq!(sizes.len(), 1);
                let done = LookupPrivilegeName::resume(Lsa { policies: &policies, guest: heap.guest() }, next, Some(vec![0x2000]));
                prop_assert_eq!(done, Ok(Step::Done(Answer::new(SUCCESS))));
                prop_assert_eq!(heap.guest().words(OUT), Ok([0x2000]));
                prop_assert_eq!(text(&mut heap, 0x2000), name.encode_utf16().collect::<Vec<_>>());
            }
        }
    }

    /// 利用者の名前はいつも、機械の名前は頼んだときだけ渡る。
    #[test]
    fn the_user_and_the_machine_are_named(both: bool) {
        let mut heap = SoleHeap::new();
        let policies = Policies::default();
        let domain = if both { VALUE } else { Va::new(0) };
        let started = GetUserName::start(Lsa { policies: &policies, guest: heap.guest() }, (WordOut::narrow(OUT), WordOut::narrow(domain)));
        let Ok(Step::Ask(Allocate(sizes), next)) = started else { return Err(TestCaseError::fail("名前を渡さない")) };
        prop_assert_eq!(sizes.len(), if both { 2 } else { 1 });
        let done = GetUserName::resume(Lsa { policies: &policies, guest: heap.guest() }, next, Some(vec![0x2000, 0x3000]));
        prop_assert_eq!(done, Ok(Step::Done(Answer::fail(WinError::SUCCESS, SUCCESS))));
        prop_assert_eq!(text(&mut heap, 0x2000), USER_NAME.encode_utf16().collect::<Vec<_>>());
        prop_assert_eq!(heap.guest().words(VALUE), Ok([if both { 0x3000 } else { 0xCCCC_CCCC }]));
        if both {
            prop_assert_eq!(text(&mut heap, 0x3000), MACHINE_NAME.encode_utf16().collect::<Vec<_>>());
        }
    }

    /// 測った NTSTATUS だけがエラーになる。
    #[test]
    fn a_status_becomes_its_error(status in prop_oneof![Just(0u32), Just(0xC000_0008), Just(0xC000_0022), any::<u32>()]) {
        let mut heap = SoleHeap::new();
        let done = lsa_nt_status_to_win_error(heap.guest(), (Number(status),));
        prop_assert_eq!(done.ok(), dos_error(status).map(|error| Answer::new(error.number())));
    }

    /// ブロックと NULL だけが返せて、返したブロックは二度返せない。
    #[test]
    fn only_blocks_are_freed(size in 1u32..64) {
        let mut heap = SoleHeap::new();
        let block = heap.take(size, false).unwrap().unwrap();
        for at in [0, block] {
            prop_assert_eq!(lsa_free_memory(&mut heap, (Ptr::new(u64::from(at)),)), Ok(Answer::new(SUCCESS)));
        }
        prop_assert!(matches!(lsa_free_memory(&mut heap, (Ptr::new(u64::from(block)),)), Err(Halt::Refused(_))));
    }
}
