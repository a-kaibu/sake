//! 始まりと範囲の全ての値の証明 (`start_of`・`fits`)。

use super::{Asked, Cursor, fits, start_of};

/// 位置は、負でない値はそのまま。負の値は、書き込みの -1 が終わり、FILE_FLAG_OVERLAPPED でないファイルの -2 が今の位置で、他は拒む。
#[kani::proof]
#[kani::unwind(1)]
fn overlapped_offsets() {
    let (offset, reading, asynchronous): (u64, bool, bool) = (kani::any(), kani::any(), kani::any());
    let (position, length): (u64, u64) = (kani::any(), kani::any());
    let start = start_of(offset, Asked { reading, asynchronous }, Cursor { position, length });
    match offset.cast_signed() {
        0.. => assert_eq!(start, Some(offset)),
        -1 => assert_eq!(start, (!reading).then_some(length)),
        -2 => assert_eq!(start, (!asynchronous).then_some(position)),
        _ => assert_eq!(start, None),
    }
}

/// 範囲の終わりが符号つきの 64 ビットに収まるものだけを受ける。
#[kani::proof]
#[kani::unwind(1)]
fn overlapped_ranges_fit() {
    let (at, len): (u64, u32) = (kani::any(), kani::any());
    assert_eq!(fits(at, len), u128::from(at) + u128::from(len) < 1 << 63);
}
