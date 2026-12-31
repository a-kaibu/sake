//! DC の無い表では、どの関数も DC でないハンドルの答えになる。

use proptest::prelude::*;
use sake_winapi::args::{DataLength, Hdc, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Lettered, get_char_abc_widths_a, get_char_abc_widths_float_a, get_char_abc_widths_float_w, get_char_abc_widths_i, get_char_abc_widths_w, get_char_width_a, get_char_width_float_a, get_char_width_float_w, get_char_width_i, get_char_width_w};
use crate::lettering::tests::asked;

/// 番号の並びの関数。
type Listed = fn(Lettered<'_>, (Hdc, Number, DataLength, Va, Va)) -> Result<Answer, Halt>;

proptest! {
    /// DC でないハンドルは FALSE。番号の並びが 0 個なら、送り幅の関数は TRUE、ABC の関数は FALSE。
    #[test]
    fn the_width_functions_answer_without_a_dc(live in 1u32.., count in 1u32..8) {
        let range = (Hdc(live), Number(0x41), Number(0x42), Va::new(0));
        for call in [get_char_width_a, get_char_width_w, get_char_width_float_a, get_char_width_float_w, get_char_abc_widths_a, get_char_abc_widths_w, get_char_abc_widths_float_a, get_char_abc_widths_float_w] {
            prop_assert_eq!(asked(live, |lent| call(lent, range)), Some(0));
        }
        let listed: [(Listed, u32); 2] = [(get_char_width_i, 1), (get_char_abc_widths_i, 0)];
        for (call, none) in listed {
            prop_assert_eq!(asked(live, |lent| call(lent, (Hdc(live), Number(0), DataLength(0), Va::new(0), Va::new(0)))), Some(none));
            prop_assert_eq!(asked(live, |lent| call(lent, (Hdc(live), Number(0), DataLength(count), Va::new(0), Va::new(0)))), Some(0));
        }
    }
}
