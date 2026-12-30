//! ペンの太さの単位の、全ての番号についての性質。

use super::{Pen, Spec};
use sake_vector::real::Real;

/// 受け取る単位は 0 と 2 から 6 だけで、色・太さ・単位はそのまま残る。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_pen_units() {
    let (color, unit): (u32, u32) = (kani::any(), kani::any());
    let width = Real::from_bits(kani::any());
    match Pen::of(Spec { color, width, unit }) {
        Some(pen) => assert!(matches!(unit, 0 | 2..=6) && pen.unit == unit && pen.color == color && pen.width.bits() == width.bits()),
        None => assert!(unit == 1 || unit > 6),
    }
}
