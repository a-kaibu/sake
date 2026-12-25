//! CreateIconIndirect の大きさと熱点の、任意の大きさについての性質。

use super::{extent, hot_spot};

/// 色の面があれば同じ大きさのときだけ作れて、無ければ高さが半分。アイコンの熱点は絵の中で、カーソルの熱点は渡した値のまま。
#[kani::proof]
#[kani::unwind(1)]
fn user_icon_extent() {
    let (mask, asked): ((u32, u32), (u32, u32)) = (kani::any(), kani::any());
    let color: Option<(u32, u32)> = kani::any();
    let size = extent(mask, color);
    match color {
        Some(color) => assert!(size.is_some() == (color.0 == mask.0 && color.1 == mask.1)),
        None => assert!(size.is_some_and(|(width, height)| width == mask.0 && (height * 2 == mask.1 || height * 2 + 1 == mask.1))),
    }
    let Some((width, height)) = size else { return };
    let (x, y) = hot_spot(false, asked, (width, height));
    assert!(x.cast_unsigned() == asked.0 && y.cast_unsigned() == asked.1);
    let (x, y) = hot_spot(true, asked, (width, height));
    assert!(width == 0 || (x >= 0 && x.cast_unsigned() < width));
    assert!(height == 0 || (y >= 0 && y.cast_unsigned() < height));
}
