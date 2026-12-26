//! 描画のバッファの純な規則の Kani の証明。

use super::{self as rules, Change, Form};
use sake_raster::geom::{Rect, Size};

/// 番号 0 から 3 だけが形で、大きさは四角の幅と高さ (白黒は 32 の倍数へ切り上げ、上の行からの形は高さが負)。任意の番号と四角。
#[kani::proof]
#[kani::unwind(1)]
fn buffered_paint_form_and_size() {
    let format: u32 = kani::any();
    let area : Rect<i32> = kani::any();
    let Some(form) = rules::form(format) else {
        assert!(format > 3);
        return;
    };
    assert!(format <= 3);
    let wide = i64::from(area.right) - i64::from(area.left);
    let high = i64::from(area.bottom) - i64::from(area.top);
    match rules::dib_size(form, area) {
        Some(Size { width, height }) => {
            assert!(wide > 0 && high > 0);
            assert_eq!(i64::from(height), if format >= 2 { -high } else { high });
            if form == Form::TopDownMono {
                assert!(width % 32 == 0 && i64::from(width) >= wide && i64::from(width) < wide + 32);
            } else {
                assert_eq!(i64::from(width), wide);
            }
        }
        None => assert!(wide <= 0 || high <= 0 || wide > i64::from(i32::MAX) - 31 || high > i64::from(i32::MAX)),
    }
}

/// 空でない四角は逆でなく、逆の四角は空。任意の四角。
#[kani::proof]
#[kani::unwind(1)]
fn buffered_paint_turned_is_not_flat() {
    let area : Rect<i32> = kani::any();
    if rules::turned(area) {
        assert!(area.is_empty());
    } else {
        assert!(area.left <= area.right && area.top <= area.bottom);
    }
}

/// 上の 8 ビットを替えても色は変わらず、消せば 0。任意の画素と値。
#[kani::proof]
#[kani::unwind(1)]
fn buffered_paint_change_keeps_the_colour() {
    let raw: u32 = kani::any();
    let alpha: u8 = kani::any();
    assert_eq!(Change::Erase.raw(raw), 0);
    let changed = Change::Alpha(alpha).raw(raw);
    assert_eq!(changed & 0x00FF_FFFF, raw & 0x00FF_FFFF);
    assert_eq!(changed >> 24, u32::from(alpha));
}

/// 任意の数で、ハンドルが NULL でなく、数が多いほど大きいこと。
#[kani::proof]
#[kani::unwind(1)]
fn buffered_paint_handles() {
    let begun: u32 = kani::any();
    let first = rules::handle(begun);
    assert!(first != Some(0));
    if let (Some(first), Some(next)) = (first, begun.checked_add(1).and_then(rules::handle)) {
        assert!(next > first);
    }
}

/// 任意の数で、BufferedPaintInit の後の BufferedPaintUnInit が元の数に戻し、数が無いときだけ断ること。
#[kani::proof]
#[kani::unwind(1)]
fn buffered_paint_counts() {
    let inits: u32 = kani::any();
    assert_eq!(rules::left(inits).is_none(), inits == 0);
    if inits < u32::MAX {
        assert_eq!(rules::left(rules::entered(inits)), Some(inits));
    }
}
