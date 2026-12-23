//! 文字列の揃えの証明。

use super::aligned;
use super::laid::spaced;
use crate::win::division::ceil_div;

/// 任意の揃えと、32 ビットの位置・大きさで、横は 2 が幅・6 が幅の半分 (奇数なら大きい方)・他が 0、縦は 8 が高さ・0x18 が上がり・他が 0 だけ戻る。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_text_aligned() {
    let align: u32 = kani::any();
    let values: [i32; 5] = [kani::any(), kani::any(), kani::any(), kani::any(), kani::any()];
    let [x, y, width, height, ascent] = [i64::from(values[0]), i64::from(values[1]), i64::from(values[2]), i64::from(values[3]), i64::from(values[4])];
    let (left, top) = aligned(align, x, y, width, height, ascent);
    let across = if align & 6 == 2 { width } else if align & 6 == 6 { ceil_div(width, 2) } else { 0 };
    let down = if align & 0x18 == 0x18 { ascent } else if align & 0x18 == 8 { height } else { 0 };
    assert!(x - left == across && y - top == down);
}

/// 任意の幅と間隔で、進みは和が正なら和、他は幅のまま。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_spaced_advance() {
    let (width, extra): (i32, i32) = (kani::any(), kani::any());
    let (width, extra) = (i64::from(width), i64::from(extra));
    let step = spaced(width, extra);
    assert!(step == if width + extra > 0 { width + extra } else { width });
}
