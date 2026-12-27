//! 位置を渡す読み書きの Kani ハーネス。

use sake::win::kernel32::overlapped::Quiet;
use crate::overlapped::fits;
use crate::overlapped::quieter;
use crate::overlapped::start_of;

/// 位置は、負でない値はそのまま。負の値は、書き込みの -1 が終わり、FILE_FLAG_OVERLAPPED でないファイルの -2 が今の位置で、他は拒む。
#[kani::proof]
#[kani::unwind(1)]
fn overlapped_offsets() {
    let (offset, reading, asynchronous): (u64, bool, bool) = (kani::any(), kani::any(), kani::any());
    let (position, length): (u64, u64) = (kani::any(), kani::any());
    let start = start_of(offset, reading, asynchronous, position, length);
    match offset.cast_signed() {
        0.. => assert_eq!(start, Some(offset)),
        -1 => assert_eq!(start, (!reading).then_some(length)),
        -2 => assert_eq!(start, (!asynchronous).then_some(position)),
        _ => assert_eq!(start, None),
    }
}

/// 旗は足すだけで消えず、知らないビットと、FILE_FLAG_OVERLAPPED でないファイルの 0 でない旗は拒む。
#[kani::proof]
#[kani::unwind(1)]
fn overlapped_notification_modes() {
    let flags: u32 = kani::any();
    let before = if kani::any() { Some(Quiet { port: kani::any(), handle: kani::any() }) } else { None };
    let after = quieter(before, flags);
    assert_eq!(after.is_some(), flags <= 3 && (before.is_some() || flags == 0));
    if let Some(after) = after {
        let before = before.unwrap_or_default();
        assert_eq!(after, Quiet { port: before.port || flags & 1 != 0, handle: before.handle || flags & 2 != 0 });
    }
}

/// 範囲の終わりが符号つきの 64 ビットに収まるものだけを受ける。
#[kani::proof]
#[kani::unwind(1)]
fn overlapped_ranges_fit() {
    let (at, len): (u64, u32) = (kani::any(), kani::any());
    assert_eq!(fits(at, len), u128::from(at) + u128::from(len) < 1 << 63);
}
