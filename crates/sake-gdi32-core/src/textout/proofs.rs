//! TextOut の長さと揃えの証明。

use sake_geom::{Point, Size};

use super::*;

/// 負の長さ・既定のフォントの長さ 0・それ以外を、全ての u32 の長さで分ける。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_text_length() {
    let len: u32 = kani::any();
    let stock: bool = kani::any();
    let wanted = if len > 0x7FFF_FFFF {
        TextLength::Negative
    } else if len == 0 && stock {
        TextLength::Skip
    } else {
        TextLength::Draw
    };
    assert_eq!(text_length(len, stock), wanted);
}

/// 任意の揃えと、32 ビットの位置・大きさで、横は 2 が幅・6 が幅の半分 (奇数なら大きい方)・他が 0、縦は 8 が高さ・0x18 が上がり・他が 0 だけ戻る。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_text_aligned() {
    let align: u32 = kani::any();
    let values: [i32; 5] = [kani::any(), kani::any(), kani::any(), kani::any(), kani::any()];
    let [x, y, width, height, ascent] = [i64::from(values[0]), i64::from(values[1]), i64::from(values[2]), i64::from(values[3]), i64::from(values[4])];
    let got = aligned(align, Point { x, y }, Size { width, height }, ascent);
    let across = if align & 6 == 2 { width } else if align & 6 == 6 { (width >> 1) + (width & 1) } else { 0 };
    let down = if align & 0x18 == 0x18 { ascent } else if align & 0x18 == 8 { height } else { 0 };
    assert!(x - got.x == across && y - got.y == down);
}
