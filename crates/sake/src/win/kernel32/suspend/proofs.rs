//! 停止の数の上限 (`below_limit`) と CONTEXT の部分の範囲 (`part`) の性質。Windows 実機との照合は guest/suspend.c の縦断試験。

use super::{below_limit, part};

/// 止められるのは数が 127 に足りないときだけで、止めた後の数は 127 を超えない。
#[kani::proof]
#[kani::unwind(1)]
fn suspend_limit() {
    let previous: u32 = kani::any();
    assert_eq!(below_limit(previous), previous <= 126);
}

/// 0x3F までの一つの旗だけが範囲を持ち、範囲は語の境で CONTEXT の中にあって、旗の欄と重ならず、互いに重ならない。
#[kani::proof]
#[kani::unwind(1)]
fn context_part_ranges() {
    let flag: u32 = kani::any();
    let other: u32 = kani::any();
    match part(flag) {
        Some((from, to)) => {
            assert!(flag & 0x3F == flag && flag.count_ones() == 1);
            assert!(from >= 4 && from < to && to <= 716 && from % 4 == 0 && to % 4 == 0);
            if let Some((start, end)) = part(other)
                && flag != other
            {
                assert!(to <= start || end <= from);
            }
        }
        None => assert!(flag & 0x3F != flag || flag.count_ones() != 1),
    }
}
