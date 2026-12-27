//! 命令の実行が向ける描き方と、ClearType の互換の幅の比。

use super::super::vector::muldiv;
use super::super::{PIXEL, Ppem, scaled};

/// 命令の実行が向ける描き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Raster {
    /// 白黒の描画。
    Bilevel,
    /// GDI の灰色の滑らかさの描画。白黒の升目で、射影の丸め・斜めの動き・細い所の補い方は ClearType と同じ。
    Grayscale,
    /// ClearType の描画。比は実行する字の送り幅のもの。
    ClearType(Compatible),
    /// DirectWrite の自然な測り方。ClearType の丸めで実行し、点を白黒の幅へ寄せず、GETINFO は互換の幅を答えない。
    Natural,
}

impl Raster {
    /// 横を画素より細かい升目で扱う描き方か。
    ///
    /// # 契約
    /// - 後: ClearType と DirectWrite の自然な測り方は真 @test(only_bilevel_works_in_whole_pixels)
    #[must_use]
    pub const fn subpixel(self) -> bool {
        matches!(self, Raster::ClearType(_) | Raster::Natural)
    }
}

/// 16.16 の 1。
const ONE_SIXTEEN: i64 = 1 << 16;
/// 白黒の描画の送り幅の、大きさを掛けただけの送り幅に対する比 (16.16)。点を横へ寄せる量を決める。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Compatible(i64);

impl Compatible {
    /// em の単位の送り幅 `units` に大きさ `size` を掛けた、大きさを掛けただけの送り幅 (1/64 画素)。
    ///
    /// # 契約
    /// - 拒む: `upm` が 0 か、溢れれば `None`
    /// - 後: 送り幅に横の大きさを掛けた値 @test(the_compatible_ratio_is_one_for_equal_advances)
    #[must_use]
    pub fn linear(units: i64, size: Ppem, upm: u16) -> Option<i64> {
        scaled(units, i64::from(size.wide).checked_mul(PIXEL)?, i64::from(upm))
    }

    /// 大きさを掛けただけの送り幅が `linear` (1/64 画素)、白黒の描画の送り幅が `pixels` 画素の字の比。
    ///
    /// # 契約
    /// - 拒む: 溢れれば `None`
    /// - 後: `linear` が 0 なら 1、他は二つの送り幅の 16.16 の比 @test(the_compatible_ratio_is_one_for_equal_advances)
    #[must_use]
    pub fn of(linear: i64, pixels: u16) -> Option<Compatible> {
        if linear == 0 {
            return Some(Compatible(ONE_SIXTEEN));
        }
        muldiv(i64::from(pixels).checked_mul(PIXEL)?, ONE_SIXTEEN, linear).map(Compatible)
    }

    /// 比と 1 との差に `x` を掛けて `over` で割る。
    pub(super) fn apart(self, x: i64, over: i64) -> Option<i64> {
        muldiv(x, self.0.checked_sub(ONE_SIXTEEN)?, ONE_SIXTEEN.checked_mul(over)?)
    }

    /// 送り幅の終わりを `by` だけ動かした後の比 (`linear` は動かす前の送り幅)。
    pub(super) fn widened(self, linear: i64, by: i64) -> Option<Compatible> {
        let now = linear.checked_add(by)?;
        if now <= 0 {
            return None;
        }
        muldiv(self.0, linear, now).map(Compatible)
    }
}

#[cfg(test)]
mod tests {
    use super::{Compatible, Raster};
    use proptest::prelude::*;

    #[test]
    fn only_bilevel_works_in_whole_pixels() {
        assert!(!Raster::Bilevel.subpixel());
        assert!(!Raster::Grayscale.subpixel());
        assert!(Raster::Natural.subpixel());
    }

    proptest! {
        #[test]
        fn every_cleartype_ratio_is_subpixel(linear in 1_i64..100_000, pixels in 0_u16..2000) {
            prop_assert!(Compatible::of(linear, pixels).map(Raster::ClearType).is_some_and(Raster::subpixel));
        }
    }
}
