use proptest::prelude::*;
use sake_winapi::alloc::SoleHeap;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::Answer;

use super::{get_user_name_a, get_user_name_w};

const BUFFER: Va = Va::new(0x100);
const SIZE: Va = Va::new(0x80);

proptest! {
    /// A 版は収まるときだけ書き、W 版は入る分だけを書く。どちらも 5 文字の入れ物から収まる。
    #[test]
    fn a_name_is_written_as_far_as_it_fits(room in prop_oneof![0u32..12, any::<u32>()]) {
        let short = Answer::fail(WinError::INSUFFICIENT_BUFFER, 0);
        let expected = if room >= 5 { Answer::new(1) } else { short };
        let mut heap = SoleHeap::new();
        heap.guest().write_words(SIZE, &[room]).unwrap();
        prop_assert_eq!(get_user_name_a(heap.guest(), (BUFFER, SIZE)), Ok(expected));
        prop_assert_eq!(heap.guest().words(SIZE), Ok([if room >= 5 { 5 } else { 10 }]));
        prop_assert_eq!(heap.read(BUFFER, 6), if room >= 5 { b"sake\0\xCC".to_vec() } else { vec![0xCC; 6] });
        let mut heap = SoleHeap::new();
        heap.guest().write_words(SIZE, &[room]).unwrap();
        prop_assert_eq!(get_user_name_w(heap.guest(), (BUFFER, SIZE)), Ok(expected));
        prop_assert_eq!(heap.guest().words(SIZE), Ok([5]));
        let written = room.min(5).saturating_mul(2);
        let mut bytes = b"s\0a\0k\0e\0\0\0".to_vec();
        bytes.truncate(usize::try_from(written).unwrap());
        bytes.resize(12, 0xCC);
        prop_assert_eq!(heap.read(BUFFER, 12), bytes);
    }
}
