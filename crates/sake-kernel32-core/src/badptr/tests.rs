//! 番地を確かめる関数の性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::DataLength;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Answer;

use super::{is_bad_code_ptr, is_bad_read_ptr, is_bad_string_ptr_a, is_bad_string_ptr_w, is_bad_write_ptr};

const AT: u32 = 0x1_0000;

proptest! {
    #[test]
    fn only_ranges_inside_the_memory_are_good(len in 1_u32..32, asked in 0_u32..64) {
        let mut memory: BTreeMap<u32, u8> = (AT..AT.saturating_add(len)).map(|at| (at, 1)).collect();
        let bad = Ok(Answer::new(u32::from(asked > len)));
        prop_assert_eq!(is_bad_read_ptr(Guest::sole(&mut memory), (Va::new(AT), DataLength(asked))), bad);
        prop_assert_eq!(is_bad_write_ptr(Guest::sole(&mut memory), (Va::new(AT), DataLength(asked))), bad);
        prop_assert_eq!(is_bad_code_ptr(Guest::sole(&mut memory), (Va::new(AT),)), Ok(Answer::new(0)));
        // 終わりの 0 が無いので、文字は読める所を超えて求めると読めない所に当たる。
        prop_assert_eq!(is_bad_string_ptr_a(Guest::sole(&mut memory), (Va::new(AT), DataLength(asked))), bad);
        let wide = Ok(Answer::new(u32::from(asked > len / 2)));
        prop_assert_eq!(is_bad_string_ptr_w(Guest::sole(&mut memory), (Va::new(AT), DataLength(asked))), wide);
    }
}
