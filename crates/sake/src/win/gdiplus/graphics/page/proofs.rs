//! 描く先の単位と画素の境の、全ての値についての性質。

use super::{Unit, raised};

/// 番号と単位は、1 から 6 で一対一に対応する。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_page_units() {
    let raw: u32 = kani::any();
    match Unit::of(raw) {
        Some(unit) => assert!((1..=6).contains(&raw) && unit.number() == raw),
        None => assert!(raw == 0 || raw > 6),
    }
}

/// 切り上げた画素は、位置以上の最小の境。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_pixel_edges() {
    let at: i32 = kani::any();
    let edge = i64::from(raised(at)) * 16;
    assert!(edge >= i64::from(at) && edge - i64::from(at) < 16);
}
