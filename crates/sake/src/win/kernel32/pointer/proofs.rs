//! EncodePointer・DecodePointer の値の作り方 (`encode`・`decode`) の全ての u32 についての性質。ハンドラは
//! この値を返すだけで最後のエラーを変えない。Windows 実機との照合は guest/pointer.c の縦断試験。

use super::{COOKIE, decode, encode};

/// 範囲: encode・decode の全 u32。互いに逆で、測った回し方と cookie の形。
#[kani::proof]
#[kani::unwind(1)]
fn pointer_encoding_round_trip() {
    let value: u32 = kani::any();
    // 戻すと元に戻り、隠すのは単射 (逆向きにも戻る)。
    assert_eq!(decode(encode(value)), value);
    assert_eq!(encode(decode(value)), value);
    // 測った形: cookie との排他的論理和を cookie の下位 5 ビットだけ右へ回す。
    assert_eq!(encode(value).rotate_left(COOKIE & 0x1F), value ^ COOKIE);
}
