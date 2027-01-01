//! アルファから覆いを作る (AlphaToCoverageEnable)。標本が一つの描く先では、画素の位置で決まる 8x8 の閾値を、アルファが超えた画素だけを塗る
//! (guest/d3d11a2c.golden)。

use crate::dither::BAYER8;
use sake_num::{Absent, OrAbsent as _};

/// 画素 (`column`, `row`) の閾値。順位 r の閾値は (67 + 6r) / 512。
///
/// # 契約
/// - 後: 0 より大きく 1 より小さい @test(every_place_has_its_own_threshold)
fn threshold(column: u16, row: u16) -> f32 {
    let at = usize::from(row & 7).saturating_mul(8).saturating_add(usize::from(column & 7));
    let rank = BAYER8.as_flattened().get(at).copied().absent(Absent::PastEnd, 0);
    f32::from(u16::from(rank).saturating_mul(6).saturating_add(67)) / 512.0
}

/// 出力の 0 番のアルファの語 `alpha` の画素 (`column`, `row`) を塗るか。非数と無限大は塗らない。
///
/// # 契約
/// - 後: アルファが有限で閾値より大きいときだけ真 @test(only_finite_alpha_above_the_threshold_covers)
pub(in crate::shading) fn covered(column: u16, row: u16, alpha: u32) -> bool {
    let alpha = f32::from_bits(alpha);
    alpha.is_finite() && alpha > threshold(column, row)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{covered, threshold};

    #[test]
    fn every_place_has_its_own_threshold() {
        let mut found: Vec<u32> = (0..8u16).flat_map(|row| (0..8u16).map(move |column| threshold(column, row).to_bits())).collect();
        found.sort_unstable();
        assert_eq!(found, (0..64u16).map(|rank| (f32::from(rank * 6 + 67) / 512.0).to_bits()).collect::<Vec<_>>());
    }

    proptest! {
        #[test]
        fn only_finite_alpha_above_the_threshold_covers(column in any::<u16>(), row in any::<u16>(), alpha in any::<u32>()) {
            let value = f32::from_bits(alpha);
            prop_assert_eq!(covered(column, row, alpha), value.is_finite() && value > threshold(column % 8, row % 8));
        }
    }
}
