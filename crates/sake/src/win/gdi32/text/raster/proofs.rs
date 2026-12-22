//! 測った形の規則の証明 (docs/proofs.tsv)。

use super::is_measured_shape;

/// 高さ・太さ・文字集合のどれか一つでも測った値でなければ拒む。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_raster_measured() {
    let (height, weight, charset): (i32, u32, u8) = kani::any();
    let measured = (height == -11 || height == -12) && (weight == 0 || weight == 400) && charset == 1;
    assert_eq!(is_measured_shape(height, weight, charset), measured);
    kani::cover!(measured);
    kani::cover!(!measured);
}
