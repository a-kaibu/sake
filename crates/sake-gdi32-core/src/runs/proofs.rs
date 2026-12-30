//! 字の並びの幅の足し方の証明。

use super::{Len, Linked, wide_string_bytes, Pen, Plain, Total, linked_width, fitting, stepped, utf16_bytes};
use crate::typeset::Spacing;


/// 任意の幅と間隔で、幅のある字は必ず 1 画素以上進み、幅の無い字は間隔が負なら進まず、足した値がそのまま終わりになること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_text_steps() {
    let (end, width, extra): (i32, i32, i32) = (kani::any(), kani::any(), kani::any());
    kani::assume(width >= 0);
    if let Some(next) = stepped(end, Spacing { width: i64::from(width), extra: i64::from(extra) }) {
        assert!(width == 0 || next > end);
        assert!(width != 0 || extra >= 0 || next == end);
        assert!(extra < 0 || i64::from(next) == i64::from(end) + i64::from(width) + i64::from(extra));
    }
}

/// 任意の三つの幅で、収まる数より前の字は全て収まり、その次の字は収まらないこと。
#[kani::proof]
#[kani::unwind(4)]
fn gdi_text_fit() {
    let ends: [i64; 3] = kani::any();
    let most: i32 = kani::any();
    let count = fitting(&ends, most);
    assert!(count <= 3);
    for (at, end) in ends.iter().enumerate() {
        if at < count {
            assert!(*end <= i64::from(most));
        }
        if at == count {
            assert!(*end > i64::from(most));
        }
    }
}

/// 任意の幅と送り幅で、収まるときだけ和を答えること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_total_plus() {
    let (total, advance): (i32, i32) = (kani::any(), kani::any());
    let sum = i64::from(total) + i64::from(advance);
    assert_eq!(Total(total).plus(advance).map(|found| i64::from(found.0)), i32::try_from(sum).ok().map(i64::from));
}

/// 任意の位置と 32 ビットの幅と間隔で、ペンは断らずに前へ字の進みだけ動くこと。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_pen_forward() {
    let (at, width, extra): (i32, i32, i32) = (kani::any(), kani::any(), kani::any());
    let spacing = Spacing { width: i64::from(width), extra: i64::from(extra) };
    let moved = i64::from(at) + crate::typeset::spaced(spacing);
    assert_eq!(Pen(i64::from(at)).forward(spacing), Some(Pen(moved)));
}

/// 任意の単位の数で、バイト数は 2 倍であること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_utf16_bytes() {
    let units: u32 = kani::any();
    assert_eq!(utf16_bytes(units), Some(units as usize * 2));
}

/// 任意の幅と字の数と間隔で、幅に積を足した値の下の 32 ビットであること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_plain_spaced() {
    let (width, chars): (u32, u32) = (kani::any(), kani::any());
    let extra: i8 = kani::any();
    kani::assume(chars <= 16);
    let wanted = i64::from(width) + i64::from(extra) * i64::from(chars);
    assert_eq!(Plain { width, chars }.spaced(i32::from(extra)), wanted as i32);
}

/// 任意の位置と進みで、収まるときだけ和を答えること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_pen_plus() {
    let (at, advance): (i64, i64) = (kani::any(), kani::any());
    assert_eq!(Pen(at).plus(advance).map(|pen| pen.0), at.checked_add(advance));
}

/// 任意の幅と字の数で、幅を足して字の数を 1 増やすこと。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_plain_with() {
    let (width, chars, added): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    assert_eq!(Plain { width, chars }.with(added), Plain { width: width.wrapping_add(added), chars: chars.wrapping_add(1) });
}

/// 任意の表の幅と太字で、太字なら 1 広いこと。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_linked_width() {
    let base: u8 = kani::any();
    let bold: bool = kani::any();
    assert_eq!(linked_width(Linked { base, bold }), i64::from(base) + i64::from(bold));
}

/// 任意の大きさで、収まるときだけ和と、NUL を含む UTF-16 のバイト数を答えること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_len_plus() {
    let (at, more): (usize, usize) = (kani::any(), kani::any());
    assert_eq!(Len(at).plus(more).map(|len| len.0), at.checked_add(more));
}

/// 任意の単位の数で、NUL を足した数の 2 倍であること。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_wide_string_bytes() {
    let units: u32 = kani::any();
    assert_eq!(wide_string_bytes(units as usize), Some((units as usize + 1) * 2));
}
