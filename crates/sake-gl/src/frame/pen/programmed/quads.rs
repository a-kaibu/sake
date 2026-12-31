//! 画面の差を読むプログラムの、2×2 の画素の組の切り方 (guest/gl2deriv.golden)。
//!
//! 互換パックは Direct3D の上で描く。画面のフレームバッファーは上下を返して描くので、組の行は面の高さで決まり、
//! 差の元になる上の行は窓の上の行になる。テクスチャなどのフレームバッファーは返さないので、窓の下の行が元になる。

/// 組の行の切り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rows {
    /// 画面の、高さ `height` の面。上の行から二行ずつ。
    Flipped {
        /// 面の高さ。
        height: u32,
    },
    /// 画面に出さない面。下の行から二行ずつ。
    Ascending,
}

impl Rows {
    /// 画素 (`x`, `y`) (`y` は下から) を含む組の四つの画素の、この画素からの右と上へのずれと、この画素の番号。
    /// 順は Direct3D の左上・右上・左下・右下。
    ///
    /// # 契約
    /// - 後: 番号の指すずれは 0 で、四つは 2×2 の形 @test(quads_hold_their_pixel)
    pub(crate) fn quad(self, x: u32, y: u32) -> ([[f32; 2]; 4], usize) {
        let column = x & 1;
        let (row, below) = match self {
            Rows::Flipped { height } => (height.saturating_sub(1).saturating_sub(y) & 1, -1.0),
            Rows::Ascending => (y & 1, 1.0),
        };
        let left = if column == 0 { 0.0 } else { -1.0 };
        let top = if row == 0 { 0.0 } else { -below };
        let offsets = [[left, top], [left + 1.0, top], [left, top + below], [left + 1.0, top + below]];
        let own = match (row, column) {
            (0, 0) => 0,
            (0, _) => 1,
            (_, 0) => 2,
            _ => 3,
        };
        (offsets, own)
    }

    /// `dFdy` に掛ける、`ddy` の向き。
    ///
    /// # 契約
    /// - 後: 返して描く面は -1、他は 1 @test(quads_hold_their_pixel)
    pub(super) const fn turned(self) -> f32 {
        match self {
            Rows::Flipped { .. } => -1.0,
            Rows::Ascending => 1.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::Rows;

    proptest! {
        #[test]
        fn quads_hold_their_pixel(x in 0u32..4096, y in 0u32..4096, height in prop::option::of(1u32..4096)) {
            let rows = height.map_or(Rows::Ascending, |height| Rows::Flipped { height: height.max(y.saturating_add(1)) });
            let (offsets, own) = rows.quad(x, y);
            prop_assert_eq!(offsets.get(own), Some(&[0.0, 0.0]));
            let [[left, top], [right, same], [under, bottom], [last, low]] = offsets;
            prop_assert!(right - left == 1.0 && same == top && under == left && last == right && low == bottom);
            prop_assert_eq!(bottom - top, rows.turned());
        }
    }
}
