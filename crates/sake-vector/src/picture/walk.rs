//! 絵の画素を取る位置の歩みと、二つの画素の混ぜ方。

use sake_save::Save;
use crate::form::count;
use crate::image::{Image, Pixel};
use crate::Refusal;
use crate::real::Real;
use super::{OVERFLOW, UNIT};

/// 一方の向きの、画素から位置への歩き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Walk {
    /// 初めの画素の位置 (16.16)。
    #[save(1)]
    pub(super) start: i32,
    /// 一画素の進み (16.16)。
    #[save(2)]
    pub(super) step: i32,
    /// 初めの画素。
    #[save(3)]
    pub(super) first: u32,
}

impl Walk {
    /// 画素 `first` の真ん中から `end` の前まで、一画素に `step` 進み、0 の位置が `offset` の歩き。
    ///
    /// # 契約
    /// - 拒む: 位置か進みが 16.16 に入らなければ `WideSampling`
    /// - 後: 初めの位置と進みを、それぞれ最も近い 16.16 にした歩き @test(sake::guests d2dpaint::the_default_host_matches_windows)
    pub fn new(ends: [u32; 2], step: Real, offset: Real) -> Result<Walk, Refusal> {
        let [first, end] = ends;
        let fixed = |value: Real| {
            let value = value * UNIT;
            if value.abs().below(OVERFLOW) { Ok(value.nearest()) } else { Err(Refusal::WideSampling) }
        };
        let walk = Walk { start: fixed(step * (count(first) + Real::HALF) + offset)?, step: fixed(step)?, first };
        let last = i64::from(walk.step).wrapping_mul(i64::from(end.saturating_sub(first))).wrapping_add(i64::from(walk.start));
        if i32::try_from(last).is_ok() { Ok(walk) } else { Err(Refusal::WideSampling) }
    }

    /// 画素 `at` の位置 (16.16)。
    ///
    /// # 契約
    /// - 後: 初めの位置に、進んだ画素の数だけ進みを足した位置 @kani(d2d_walks)
    pub(super) const fn position(&self, at: u32) -> i32 {
        self.start.wrapping_add(self.step.wrapping_mul(at.wrapping_sub(self.first).cast_signed()))
    }

    /// 画素 `at` の位置の、整数と 256 段の重み。
    ///
    /// # 契約
    /// - 後: 24.8 に丸めた位置の、整数の部分と小数の部分 @kani(d2d_walks) @test(sake::guests d2dpaint::the_default_host_matches_windows)
    #[must_use]
    pub const fn weighted(&self, at: u32) -> (i32, u8) {
        let place = self.position(at).wrapping_add(128) >> 8;
        let [weight, ..] = place.to_le_bytes();
        (place >> 8, weight)
    }
}

/// 二つの画素 `a` と `b` を、重み `weight` / 256 で混ぜた画素。
///
/// # 契約
/// - 後: バイトごとに丸めた重み付きの平均。どのバイトも二つの間 @kani(d2d_weighted_bytes) @test(sake::guests d2dpaint::the_default_host_matches_windows)
#[must_use]
pub fn between([a, b, c, d]: Pixel, [e, f, g, h]: Pixel, weight: u8) -> Pixel {
    let mixed = |from: u8, to: u8| {
        let whole = u32::from(from).wrapping_mul(256_u32.wrapping_sub(u32::from(weight))).wrapping_add(u32::from(to).wrapping_mul(u32::from(weight)));
        let [_, value, ..] = whole.wrapping_add(128).to_le_bytes();
        value
    };
    [mixed(a, e), mixed(b, f), mixed(c, g), mixed(d, h)]
}

/// ビットマップを描く頼み。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Drawing {
    /// 引く画素。
    #[save(1)]
    pub image: Image,
    /// 1/96 インチあたりの画素の数。
    #[save(2)]
    pub scale: [Real; 2],
    /// 濃さ。
    #[save(3)]
    pub opacity: Real,
    /// 周りの画素と混ぜるか。
    #[save(4)]
    pub linear: bool,
    /// 透けを見ないか。
    #[save(5)]
    pub opaque: bool,
}
