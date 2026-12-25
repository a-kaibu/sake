//! TRACKMOUSEEVENT の頼みの読み方の性質。Windows 実機との照合は guest/track.c と guest/trackcc.c。

use super::{Asked, told};
use crate::win::user32::Hwnd;

/// 任意の 16 バイトで、頼みが大きさと旗だけで決まり、TME_LEAVE のウィンドウが三つ目の語であること。追跡の答えを頼みとして読み直すと、
/// 追跡していれば同じウィンドウの追跡になること。
#[kani::proof]
#[kani::unwind(1)]
fn track_mouse_asked() {
    let [size, flags, hwnd, hover]: [u32; 4] = kani::any();
    let asked = Asked::of(joined([size, flags, hwnd, hover]));
    assert_eq!(asked == Asked::BadSize, size != 16);
    assert_eq!(asked == Asked::Query, size == 16 && flags == 0x4000_0000);
    assert_eq!(asked == Asked::Leave(hwnd), size == 16 && flags == 2);
    assert_eq!(Asked::of(joined(told(Some(Hwnd(hwnd))))), Asked::Leave(hwnd));
    assert!(matches!(told(None), [16, 0, 0, 0]));
}

/// 四つの語を並べた 16 バイト。
fn joined(words: [u32; 4]) -> [u8; 16] {
    let [a, b, c, d] = words;
    let (a, b, c, d) = (a.to_le_bytes(), b.to_le_bytes(), c.to_le_bytes(), d.to_le_bytes());
    [a[0], a[1], a[2], a[3], b[0], b[1], b[2], b[3], c[0], c[1], c[2], c[3], d[0], d[1], d[2], d[3]]
}
