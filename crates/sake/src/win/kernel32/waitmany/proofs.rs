//! 複数の対象の待ちの純粋な部分 ([`countable`]・[`at`]) の性質。Windows 実機との照合は guest/waitmany.c の縦断試験。

use super::{at, countable};
use crate::win::error::{WAIT_ABANDONED, WAIT_OBJECT_0};

/// 待てる数は 1 から 64 だけ。
#[kani::proof]
#[kani::unwind(1)]
fn wait_counts_one_to_sixty_four() {
    let count: u32 = kani::any();
    assert_eq!(countable(count), (1..=64).contains(&count));
}

/// 待てる数の位置はどれも失敗せず、答えから種類と位置が一つに決まる (WAIT_OBJECT_0 と WAIT_ABANDONED の範囲は重ならない)。
#[kani::proof]
#[kani::unwind(1)]
fn wait_values_keep_the_place() {
    let (count, index): (u32, u32) = (kani::any(), kani::any());
    kani::assume(countable(count) && index < count);
    let abandoned: bool = kani::any();
    let Ok(value) = at(if abandoned { WAIT_ABANDONED } else { WAIT_OBJECT_0 }, index) else { panic!("待てる数の位置が溢れた") };
    assert_eq!(value >= WAIT_ABANDONED, abandoned);
    assert_eq!(value % 128, index);
}
