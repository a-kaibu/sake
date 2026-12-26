//! 旗の決まりの証明。Windows 実機との照合は guest/datefmt.c の縦断試験。

use super::{LEFT_MARK, RIGHT_MARK, Call, DateFlags, date_flags, time_flags};
use crate::dates::render::DateStyle;

/// 全ての旗で、受け付けるのは書式を選ぶ旗と向きの旗が高々一つで知らない旗が無いときだけ (LOCALE_USE_CP_ACP の 0x40000000 は知っている旗)。書式を渡すと選ぶ旗と上書きの旗は断る。
#[kani::proof]
#[kani::unwind(1)]
fn date_flag_rules() {
    let flags: u32 = kani::any();
    let given: bool = kani::any();
    let wide: bool = kani::any();
    let choosing = (flags & 0xB).count_ones();
    let directions = (flags & 0x70).count_ones();
    let known = flags & 0x3FFF_FF80 == 0;
    let narrow = !wide && flags & 0x30 != 0;
    let clash = given && (choosing > 0 || flags >> 31 != 0);
    match date_flags(flags, Call { given, wide }) {
        None => assert!(!known || choosing > 1 || directions > 1 || narrow || clash),
        Some(DateFlags { style, eras, mark }) => {
            assert!(known && choosing <= 1 && directions <= 1 && !narrow && !clash);
            assert!((style == DateStyle::Long) == (flags & 2 != 0));
            assert!((style == DateStyle::YearMonth) == (flags & 8 != 0));
            assert!(eras == (flags & 4 != 0));
            assert!((mark == Some(RIGHT_MARK)) == (flags & 0x20 != 0));
            assert!((mark == Some(LEFT_MARK)) == (flags & 0x50 != 0));
        }
    }
}

/// 全ての旗で、受け付けるのは下の四つと、書式を渡さないときの上書きの旗だけ。
#[kani::proof]
#[kani::unwind(1)]
fn time_flag_rules() {
    let flags: u32 = kani::any();
    let given: bool = kani::any();
    let accepted = time_flags(flags, given);
    assert!(accepted.is_some() == (flags & 0x3FFF_FFF0 == 0 && !(given && flags >> 31 != 0)));
    if let Some((omit, twenty_four)) = accepted {
        let read = u32::from(omit.minutes) | u32::from(omit.seconds) << 1 | u32::from(omit.marker) << 2 | u32::from(twenty_four) << 3;
        assert!(read == flags & 0xF);
    }
}
