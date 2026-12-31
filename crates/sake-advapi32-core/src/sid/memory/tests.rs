use proptest::prelude::*;
use sake_winapi::args::{Capacity, Index, Psid, SidParts};
use sake_winapi::error::WinError;
use sake_winapi::alloc::SoleHeap;
use sake_winapi::guest::Va;
use sake_winapi::step::Answer;

use super::{copy_sid, equal_sid, get_length_sid, get_sid_identifier_authority, get_sid_length_required, get_sid_sub_authority, get_sid_sub_authority_count, initialize_sid, is_valid_sid, part_count, read_valid};

const ONE: Psid = Psid(0x100);
const TWO: Psid = Psid(0x800);

/// 版と部分の数の壊れたものも含む SID のバイト。
fn sid() -> impl Strategy<Value = Vec<u8>> {
    (prop_oneof![Just(1u8), any::<u8>()], prop_oneof![0u8..18, any::<u8>()], any::<[u8; 6]>()).prop_flat_map(|(revision, count, authority)| {
        prop::collection::vec(any::<u8>(), usize::from(count) * 4).prop_map(move |parts| [&[revision, count][..], &authority, &parts].concat())
    })
}

fn holding(bytes: &[u8]) -> SoleHeap {
    let mut heap = SoleHeap::new();
    heap.guest().write(Va::new(ONE.0), bytes).unwrap();
    heap
}

fn truth(value: bool) -> u32 {
    u32::from(value)
}

proptest! {
    /// 写しは入れ物に収まるときだけで、写した SID は元と同じ。長さは壊れた SID にも答え、正しさは版の下の 4 ビットと数で決まる。
    #[test]
    fn a_copied_sid_is_the_same(sid in sid(), room in 0u32..1100) {
        let mut heap = holding(&sid);
        let len = u32::try_from(sid.len()).unwrap();
        prop_assert_eq!(get_length_sid(heap.guest(), (ONE,)), Ok(Answer::fail(WinError::SUCCESS, len)));
        prop_assert_eq!(part_count(&mut heap.guest(), ONE), Ok(sid[1]));
        let valid = sid[0] % 16 == 1 && sid[1] <= 15;
        prop_assert_eq!(is_valid_sid(heap.guest(), (ONE,)), Ok(if valid { Answer::new(1) } else { Answer::fail(WinError::INVALID_SID, 0) }));
        prop_assert_eq!(read_valid(&mut heap.guest(), ONE), Ok(valid.then(|| sid.clone())));
        prop_assert_eq!(read_valid(&mut heap.guest(), Psid(0)), Ok(None));
        let copied = copy_sid(heap.guest(), (Capacity(room), TWO, ONE)).unwrap();
        if room < len {
            prop_assert_eq!(copied, Answer::fail(WinError::INSUFFICIENT_BUFFER, 0));
            prop_assert_eq!(heap.read(Va::new(TWO.0), 8), vec![0xCC; 8]);
        } else {
            prop_assert_eq!(copied, Answer::new(1));
            prop_assert_eq!(heap.read(Va::new(TWO.0), u32::try_from(sid.len()).unwrap()), sid);
        }
    }

    /// 等しいのはバイトが全て同じとき。一つを変えれば違う。
    #[test]
    fn sids_are_equal_when_their_bytes_are(sid in sid(), at: prop::sample::Index, flip in 0u8..3) {
        let mut heap = holding(&sid);
        let mut other = sid.clone();
        other[at.index(sid.len())] ^= flip;
        heap.guest().write(Va::new(TWO.0), &other).unwrap();
        prop_assert_eq!(equal_sid(heap.guest(), (ONE, TWO)), Ok(Answer::fail(WinError::SUCCESS, truth(flip == 0))));
    }

    /// 初めの 8 バイトだけを書き、部分が 15 個を超える数は何も書かない。
    #[test]
    fn a_begun_sid_has_its_head_only(authority: [u8; 6], count: u32) {
        let mut heap = holding(&authority);
        let done = initialize_sid(heap.guest(), (TWO, Va::new(ONE.0), SidParts(count))).unwrap();
        let count = u8::try_from(count & 0xFF).unwrap();
        let head = [&[1, count][..], &authority].concat();
        if count > 15 {
            prop_assert_eq!(done, Answer::fail(WinError::INVALID_PARAMETER, 0));
            prop_assert_eq!(heap.read(Va::new(TWO.0), 12), vec![0xCC; 12]);
        } else {
            prop_assert_eq!(done, Answer::new(1));
            prop_assert_eq!(heap.read(Va::new(TWO.0), 12), [&head[..], &[0xCC; 4]].concat());
        }
    }

    /// 番地と大きさは、読めない SID にもそのまま答える。
    #[test]
    fn places_are_told_without_reading(sid: u32, index: u32, count: u32) {
        let mut heap = SoleHeap::new();
        let told = |value| Ok(Answer::fail(WinError::SUCCESS, value));
        prop_assert_eq!(get_sid_sub_authority_count(heap.guest(), (Psid(sid),)), told(sid.wrapping_add(1)));
        prop_assert_eq!(get_sid_identifier_authority(heap.guest(), (Psid(sid),)), told(sid.wrapping_add(2)));
        prop_assert_eq!(get_sid_sub_authority(heap.guest(), (Psid(sid), Index(index))), told(sid.wrapping_add(8).wrapping_add(index.wrapping_mul(4))));
        prop_assert_eq!(get_sid_length_required(heap.guest(), (SidParts(count),)), Ok(Answer::new((count & 0xFF).wrapping_mul(4).wrapping_add(8))));
    }
}
