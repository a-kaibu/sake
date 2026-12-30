//! timeGetDevCaps の性質。

use proptest::prelude::*;
use sake_winapi::args::DataLength;
use sake_winapi::guest::{Guest, Va};

use super::time_get_dev_caps;
use crate::testing::Window;

proptest! {
    /// 範囲は、入れ物が NULL でなく 8 バイト以上のときだけ書く。
    #[test]
    fn prop_the_range_is_written_when_it_fits(size in 0_u32..32, null: bool) {
        let mut window = Window::default();
        let at = if null { 0 } else { Window::BASE };
        let answer = time_get_dev_caps(Guest::sole(&mut window), (Va::new(at), DataLength(size))).unwrap();
        let fits = !null && size >= 8;
        prop_assert_eq!(answer.value, if fits { 0 } else { 97 });
        let expected: Vec<u8> = if fits { vec![1, 0, 0, 0, 0x40, 0x42, 0x0F, 0] } else { Vec::new() };
        prop_assert_eq!(window.written(), expected);
    }
}
