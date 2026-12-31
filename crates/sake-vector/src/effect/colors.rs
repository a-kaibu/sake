//! 算術合成の画素。式は Windows 実機の画素 (guest/d2dfilter.golden) の全てに合う。

use super::tones::unit;
use super::zipped;
use crate::blend::{byte, share};
use crate::image::{Image, Pixel};
use crate::real::Real;

#[cfg(test)]
mod tests;

/// 二つの入力を持つエフェクトの画。
#[derive(Clone, Copy, Debug)]
pub struct Pair<'a> {
    /// 入力 0。
    pub first: &'a Image,
    /// 入力 1。
    pub second: &'a Image,
}

/// 同じ大きさの二つの画の画素ごとに `k[0]*a*b + k[1]*a + k[2]*b + k[3]`。透けと色を同じ式で計算し、0 から 1 に収める。
/// 大きさの違う入力は測っていないので `None`。
///
/// # 契約
/// - 後: (0, 1, 0, 0) は入力 0、(0, 0, 1, 0) は入力 1 @test(sake_vector::effect::colors::tests::single_terms_pick_an_input) @test(sake::guests d2dfilter::the_default_host_matches_windows)
#[must_use]
pub fn arithmetic(pair: Pair<'_>, [product, one, two, constant]: [Real; 4]) -> Option<Image> {
    zipped(pair, |held, other| {
        let mut pixel: Pixel = [0; 4];
        for ((made, held), other) in pixel.iter_mut().zip(held).zip(other) {
            let (a, b) = (unit(held), unit(other));
            *made = byte(share(product * a * b + one * a + two * b + constant));
        }
        pixel
    })
}
