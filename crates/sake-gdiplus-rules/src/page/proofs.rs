//! 描く先の単位の、全ての値についての性質。

use super::Unit;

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
