//! GetVersionExA の OSVERSIONINFOEXA の後ろの欄 (`ex_tail`) の値と、二つの文字の幅の構造の大きさ (`Form::tail`)。Windows 実機との照合は guest/versionex.c の縦断試験。

use crate::version::NARROW;
use crate::version::Tail;
use crate::version::WIDE;
use crate::version::ex_tail;

/// サービスパック 0.0、wSuiteMask 0x300、wProductType 1、wReserved 0。
#[kani::proof]
#[kani::unwind(1)]
fn version_ex_tail() {
    let tail = ex_tail();
    assert_eq!(u16::from_le_bytes([tail[0], tail[1]]), 0);
    assert_eq!(u16::from_le_bytes([tail[2], tail[3]]), 0);
    assert_eq!(u16::from_le_bytes([tail[4], tail[5]]), 0x300);
    assert_eq!(tail[6], 1);
    assert_eq!(tail[7], 0);
}

/// 受け取る大きさは文字の幅ごとに二つだけで、szCSDVersion の 128 文字と後ろの 8 バイトの差に合う。
#[kani::proof]
#[kani::unwind(1)]
fn version_structure_sizes() {
    let size: u32 = kani::any();
    for_width(size, NARROW.tail(size), 1);
    for_width(size, WIDE.tail(size), 2);
}

/// 一文字が `width` バイトの構造への答え `tail` を、欄を足した大きさと比べる。
fn for_width(size: u32, tail: Option<Tail>, width: u32) {
    let plain = 5 * 4 + 128 * width;
    let expected = match size {
        _ if size == plain => Some(Tail::Absent),
        _ if size == plain + 8 => Some(Tail::At(plain)),
        _ => None,
    };
    assert_eq!(tail, expected);
}
