//! パイプの大きさと覗き見の数 ([`room`]・[`message_left`]) の性質。Windows 実機との照合は guest/pipe.c の縦断試験。

use super::{message_left, room};

/// どの大きさのパイプにも置ける場所があり、「メッセージの残り」は見たバイト数と足して 0 になる。
#[kani::proof]
#[kani::unwind(1)]
fn pipe_numbers() {
    let size: u32 = kani::any();
    assert_eq!(room(size), if size == 0 { 4096 } else { size });
    let seen: u32 = kani::any();
    assert_eq!(message_left(seen).wrapping_add(seen), 0);
}
