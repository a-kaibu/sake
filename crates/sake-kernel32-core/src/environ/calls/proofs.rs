//! 大きさの規則 (`fit`・`answer`) の性質。Windows 実機との照合は guest/expandenv.c・guest/wideenv.c の縦断試験。

use super::expand::{Fit, fit};
use super::wide::{Written, answer};

/// 範囲: fit: 任意の UTF-16 の単位の数・バイトの数・書き先の大きさ。三つの答えと 32 ビットの終わり。
#[kani::proof]
#[kani::unwind(1)]
fn expand_fit_rule() {
    let units: u32 = kani::any();
    let bytes: u32 = kani::any();
    let size: u32 = kani::any();
    match fit(units, bytes, size) {
        None => assert!(size <= units && bytes == u32::MAX),
        Some(Fit::WideShort(answer)) => assert!(size <= units && answer == bytes + 1),
        Some(Fit::AnsiShort(answer)) => assert!(size > units && size < bytes && answer == bytes),
        // 全てを書くのは、書き先が UTF-16 の単位の数より大きく、0 を含むバイトの全てが収まるときだけ。
        Some(Fit::Written(answer)) => assert!(size > units && size >= bytes && answer == bytes),
    }
}

/// 全ての長さと大きさで、入れ物を超えて書かず、収まるときだけ値を書き、返す値から収まったかが分かる。
#[kani::proof]
#[kani::unwind(1)]
fn environ_wide_answer() {
    let whole: u32 = kani::any();
    let size: u32 = kani::any();
    kani::assume(whole > 0);
    let (written, returned) = answer(whole, size);
    match written {
        Written::Value => assert!(whole <= size && returned == whole - 1 && returned < size),
        Written::Empty => assert!(size > 0 && whole > size && returned == whole),
        Written::Nothing => assert!(size == 0 && returned == whole),
    }
}
