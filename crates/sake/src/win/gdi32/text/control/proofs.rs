//! 制御文字の番号の証明 (docs/proofs.tsv)。

use super::slot;

/// 全ての文字で、番号は表の中にあり、違う文字は違う番号になる。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_control_slot() {
    let (one, other): (u16, u16) = kani::any();
    let refused = one > 0x7F || matches!(one, 0 | 0x09 | 0x0A | 0x0D | 0x20..=0x7E);
    assert_eq!(slot(one).is_none(), refused);
    if let Some(at) = slot(one) {
        assert!((1..=32).contains(&at));
        assert!(slot(other) != Some(at) || one == other);
    }
}
