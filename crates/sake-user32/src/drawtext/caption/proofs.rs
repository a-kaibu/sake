//! 見出しの揃え方の Kani の検証。

use super::{Align, align_of, start};

#[kani::proof]
#[kani::unwind(1)]
fn user_caption_align() {
    let flags: u32 = kani::any();
    let align = align_of(flags);
    assert_eq!(align == Some(Align::Left), flags == 0x44);
    assert_eq!(align == Some(Align::Center), flags == 0x45);
    assert_eq!(align == Some(Align::Right), flags == 0x46);
    assert_eq!(align.is_none(), flags < 0x44 || flags > 0x46);
}

#[kani::proof]
#[kani::unwind(1)]
fn user_caption_start() {
    let (left, right, width): (i32, i32, i32) = (kani::any(), kani::any(), kani::any());
    kani::assume(width >= 0);
    let (left, right, width) = (i64::from(left), i64::from(right), i64::from(width));
    assert_eq!(start(Align::Left, left, right, width), left);
    assert_eq!(start(Align::Right, left, right, width), right - width);
    let from = start(Align::Center, left, right, width);
    let uneven = right - width + left - 2 * from;
    assert!(uneven == 0 || uneven == 1);
    assert!(from <= left || right - left > width);
}
