use proptest::prelude::*;
use sake_winapi::alloc::SoleHeap;
use sake_winapi::args::{Psid, SidKind};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::Answer;

use super::{create_well_known_sid, is_well_known_sid};

const DOMAIN: u32 = 0x100;
const MADE: u32 = 0x200;
const SIZE: u32 = 0x80;

proptest! {
    /// 作った SID はその種類に当てはまり、要る大きさより小さい入れ物には大きさだけを書く。
    #[test]
    fn a_made_sid_is_of_its_kind(kind in 0u32..130, domain: [u32; 3], given: bool, room in 0u32..80) {
        let mut heap = SoleHeap::new();
        heap.guest().write(Va::new(DOMAIN), &[1, 4, 0, 0, 0, 0, 0, 5, 21, 0, 0, 0]).unwrap();
        heap.guest().write_words(Va::new(DOMAIN + 12), &domain).unwrap();
        let base = Psid(if given { DOMAIN } else { 0 });
        heap.guest().write_words(Va::new(SIZE), &[room]).unwrap();
        let first = create_well_known_sid(heap.guest(), (SidKind(kind), base, Psid(MADE), Va::new(SIZE))).unwrap();
        let [need] = heap.guest().words(Va::new(SIZE)).unwrap();
        if first == Answer::fail(WinError::INVALID_PARAMETER, 0) {
            prop_assert_eq!(need, room);
            return Ok(());
        }
        if first != Answer::new(1) {
            prop_assert_eq!(first, Answer::fail(WinError::INSUFFICIENT_BUFFER, 0));
            prop_assert!(room < need);
            prop_assert_eq!(heap.read(Va::new(MADE), 4), vec![0xCC; 4]);
            prop_assert_eq!(create_well_known_sid(heap.guest(), (SidKind(kind), base, Psid(MADE), Va::new(SIZE))), Ok(Answer::new(1)));
        }
        prop_assert_eq!(is_well_known_sid(heap.guest(), (Psid(MADE), SidKind(kind))), Ok(Answer::fail(WinError::SUCCESS, 1)));
        prop_assert_eq!(is_well_known_sid(heap.guest(), (Psid(0), SidKind(kind))), Ok(Answer::new(0)));
    }
}
