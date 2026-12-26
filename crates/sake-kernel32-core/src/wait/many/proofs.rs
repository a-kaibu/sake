//! 数の範囲 ([`countable`]) と答えの値 ([`placed`]) の、全ての 32 ビットの値についての性質。

use super::{Taken, countable, placed};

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
    let Some(value) = placed(if abandoned { Taken::Abandoned } else { Taken::Released }, index) else { panic!("待てる数の位置が溢れた") };
    assert_eq!(value >= 0x80, abandoned);
    assert_eq!(value % 128, index);
}
