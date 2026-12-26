//! パイプへの問い合わせに返す数の性質。

use super::{Made, kind, message_left, mode_of, room, way};
use crate::pipe::link::Side;

/// どの大きさのパイプにも置ける場所があり、「メッセージの残り」は見たバイト数と足して 0 になる。
#[kani::proof]
#[kani::unwind(1)]
fn pipe_numbers() {
    let size: u32 = kani::any();
    assert_eq!(room(size), if size == 0 { 4096 } else { size });
    let seen: u32 = kani::any();
    assert_eq!(message_left(seen).wrapping_add(seen), 0);
}

/// 読み方と待ち方のビットは 0 から 3 だけで、設定にして戻すと同じになる。作りのビットは、端・区切り・計算機の三つだけで決まる。
#[kani::proof]
#[kani::unwind(1)]
fn named_pipe_modes() {
    let value: u32 = kani::any();
    match mode_of(value) {
        Some(mode) => assert_eq!(way(mode), value),
        None => assert!(value > 3),
    }
    let (server, message, local): (bool, bool, bool) = (kani::any(), kani::any(), kani::any());
    let bits = kind(if server { Side::Server } else { Side::Client }, Made { message, local });
    assert_eq!((bits & 1 != 0, bits & 4 != 0, bits & 8 != 0, bits & !13), (server, message, local, 0));
}
