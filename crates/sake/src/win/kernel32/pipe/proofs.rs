//! パイプの大きさと覗き見の数 ([`room`]・[`message_left`])、番号、権利の性質。Windows 実機との照合は guest/pipe.c の縦断試験。

use super::{LinkKey, Rights, message_left, room};

/// どの大きさのパイプにも置ける場所があり、「メッセージの残り」は見たバイト数と足して 0 になる。
#[kani::proof]
#[kani::unwind(1)]
fn pipe_numbers() {
    let size: u32 = kani::any();
    assert_eq!(room(size), if size == 0 { 4096 } else { size });
    let seen: u32 = kani::any();
    assert_eq!(message_left(seen).wrapping_add(seen), 0);
}

/// どのパイプの番号も 0 でなく、別のパイプの番号と違う。
#[kani::proof]
#[kani::unwind(1)]
fn pipe_file_numbers() {
    let (one, other): (u32, u32) = (kani::any(), kani::any());
    assert_ne!(LinkKey(one).number(), 0);
    assert_eq!(LinkKey(one).number() == LinkKey(other).number(), one == other);
}

/// 権利の和はどちらの権利も持ち、どちらにも無い権利は持たない。
#[kani::proof]
#[kani::unwind(1)]
fn pipe_rights() {
    let (one, other, third) = (Rights(kani::any()), Rights(kani::any()), Rights(kani::any()));
    let both = one.with(other);
    assert!(both.has(one) && both.has(other));
    if third.0.is_power_of_two() && both.has(third) {
        assert!(one.has(third) || other.has(third));
    }
}
