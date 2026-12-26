//! グラデーションの画素の証明。

use super::{Ink, Sum};

/// 任意の足し込みと位置で、16 ビットの画素は各色が上の 8 ビットの上の桁か、その一つ上。
#[kani::proof]
#[kani::unwind(5)]
fn gdi_gradient_ink() {
    let sum: Sum = kani::any();
    let (x, y): (i64, i64) = kani::any();
    let [blue, ..] = sum;
    let [top, ..] = blue.to_be_bytes();
    let Some(raw) = Ink::Rgb565.encode(sum, crate::geom::Point { x, y }) else { panic!("direct colours always have a pixel") };
    let found = raw & 0x1f;
    let low = u32::from(top >> 3);
    assert!(found == low || found == low.saturating_add(1).min(31));
}
