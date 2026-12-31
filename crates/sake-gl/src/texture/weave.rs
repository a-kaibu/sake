//! 段の画像から、座標の色を見つける (kikizake の opengl の tex-open-filter-*・tex-open-wrap-*・tex-draw-*、Windows 実機)。

use sake_num::{Absent, OrAbsent};
use crate::number::{narrow, real, whole};
use crate::shape::corner::zip;
use crate::texture::Target;
use crate::texture::direct::Direct;
use crate::texture::level::{Base, Level};
use crate::texture::object::{Grow, Object, Params, Step, Wrap};
use crate::texture::palette::Palette;

/// 描くときに使う段の並びと、見つけ方。
#[derive(Clone, Debug)]
pub struct Weave<'a> {
    /// 使う段。初めの段は必ずある。
    first: &'a Level,
    /// 二つ目からの段。
    rest: Vec<&'a Level>,
    /// 番号の段の色の表。
    palette: Option<&'a Palette>,
    /// 見つけ方。
    params: Params,
    /// 縦の座標を使わない一次元のものか。
    line: bool,
}

/// 0 へ寄せた整数。
///
/// # 契約
/// - 後: 小数を捨てた値 @test(sake-gl texture::cloth::tests::texels_wrap_at_the_sides)
fn cut(value: f32) -> i64 {
    whole(f64::from(value))
}

/// 整数 `value` の単精度の数。
///
/// # 契約
/// - 後: 最も近い単精度の数 @test(sake-gl texture::cloth::tests::texels_wrap_at_the_sides)
fn single(value: i64) -> f32 {
    narrow(real(value))
}

/// 幅 `size` の画像を繰り返したときの、番号 `at` の画素の、初めの一枚の中の番号。
///
/// # 契約
/// - 後: 0 以上 `size` 未満の余り。幅が 0 なら 0 @test(sake-gl texture::cloth::tests::texels_wrap_at_the_sides)
fn round_about(at: i64, size: u32) -> i64 {
    at.checked_rem_euclid(i64::from(size)).absent(Absent::OutOfRange, 0)
}

/// 幅 `size` の画像の、座標 `at` の最も近い画素。
///
/// # 契約
/// - 後: 繰り返すなら幅の余り (負の座標は右から数える)、止めるなら端まで @test(sake-gl texture::cloth::tests::texels_wrap_at_the_sides) @kani(gl_texture_sides)
pub(super) fn nearest(at: f32, size: u32, wrap: Wrap) -> i64 {
    let (wide, last) = (single(i64::from(size)), i64::from(size.saturating_sub(1)));
    match wrap {
        Wrap::Repeat if at >= 0.0 => round_about(cut(at * wide), size),
        Wrap::Repeat => last.saturating_sub(round_about(cut(-at * wide), size)),
        Wrap::Clamp if at >= 1.0 => last,
        Wrap::Clamp if at <= 0.0 => 0,
        Wrap::Clamp => cut(at * wide),
    }
}

/// 幅 `size` の画像の、座標 `at` を挟む二つの画素と、二つ目の割合。
///
/// # 契約
/// - 後: 画素の中央の間。繰り返すなら幅の余り、止めるなら端の外 (-1 と幅) もある @test(sake-gl texture::cloth::tests::texels_wrap_at_the_sides) @kani(gl_texture_sides)
pub(super) fn between(at: f32, size: u32, wrap: Wrap) -> (i64, i64, f32) {
    let wide = single(i64::from(size));
    let at = match wrap {
        Wrap::Clamp => at.clamp(0.0, 1.0),
        Wrap::Repeat => at,
    } * wide - 0.5;
    let low = cut(at.floor());
    let (high, part) = (low.saturating_add(1), at - single(low));
    match wrap {
        Wrap::Repeat => (round_about(low, size), round_about(high, size), part),
        Wrap::Clamp => (low, high, part),
    }
}

/// 一画素あたりの画素の数の二乗 `rate` の、段の番号。
///
/// # 契約
/// - 後: 二を底とする対数の半分。仮数は直線で近づける (Windows の計算と同じ) @test(sake-gl texture::cloth::tests::shrunk_images_come_from_their_levels)
fn depth(rate: f32) -> f32 {
    let bits = rate.to_bits();
    if bits == 0 {
        return 0.0;
    }
    let exponent = single(i64::from(bits >> 23 & 0xff)) - 127.0;
    let sum = exponent + (f32::from_bits(bits & 0x007f_ffff | 0x3f80_0000) - 1.0);
    // 単精度で足してから半分にする (倍精度で足す f32::midpoint とは下の桁が違う)。
    0.5 * sum
}

impl<'a> Weave<'a> {
    /// 見つけ方 `params` で描くのに使える `object` のもの。
    ///
    /// # 契約
    /// - 拒む: 段が揃っていなければ `None`
    /// - 後: 縮め方の使う段だけを持つ @test(sake-gl texture::cloth::tests::only_whole_chains_are_drawn)
    #[must_use]
    pub fn new(object: &'a Object, params: Params) -> Option<Weave<'a>> {
        let mut levels = object.chain(&params)?.into_iter();
        let first = levels.next()?;
        Some(Weave { first, rest: levels.collect(), palette: object.palette.as_ref(), params, line: object.target == Target::Line })
    }

    /// ドライバーのある機械で引くテクスチャ。[`Direct::new`] の拒む段は `None`。
    ///
    /// # 契約
    /// - 後: 使う段と見つけ方を持つ @test(sake::guests gl2round::the_default_host_matches_windows)
    #[must_use]
    pub(crate) fn direct(&self) -> Option<Direct> {
        let levels: Vec<&Level> = core::iter::once(self.first).chain(self.rest.iter().copied()).collect();
        Direct::new(&levels, self.palette, &self.params, self.line)
    }

    /// 初めの段。
    ///
    /// # 契約
    /// - 後: 描く色の成分と大きさを決める段 @test(sake-gl texture::cloth::tests::only_whole_chains_are_drawn)
    #[must_use]
    pub const fn first(&self) -> &'a Level {
        self.first
    }

    /// 貼る色の成分。番号の段は色の表のもの。
    ///
    /// # 契約
    /// - 後: 表を置いていない番号の段は色とアルファ @test(sake-gl texture::palette::tests::indices_are_dressed_through_the_table)
    #[must_use]
    pub const fn base(&self) -> Base {
        match self.first.looks().internal.base {
            Base::Index => match self.palette {
                Some(palette) => palette.base(),
                None => Base::Rgba,
            },
            base @ (Base::Alpha | Base::Luminance | Base::LuminanceAlpha | Base::Intensity | Base::Rgb | Base::Rgba) => base,
        }
    }

    /// 見つけ方。
    ///
    /// # 契約
    /// - 後: 使うテクスチャのもの @test(sake-gl texture::cloth::tests::only_whole_chains_are_drawn)
    #[must_use]
    pub const fn params(&self) -> Params {
        self.params
    }

    /// 広げるか縮めるかで見つけ方が変わるか。
    ///
    /// # 契約
    /// - 後: 段を使うか、二つの見つけ方が違えば真 @test(sake-gl texture::cloth::tests::shrunk_images_come_from_their_levels)
    #[must_use]
    pub(crate) fn depends_on_rate(&self) -> bool {
        self.params.shrink.step() != (Step::First, self.params.grow == Grow::Linear)
    }

    /// 縁を除いた `column` と `row` の画素。
    ///
    /// # 契約
    /// - 後: 縁の外は縁の色 @test(sake-gl texture::cloth::tests::texels_wrap_at_the_sides)
    fn texel(&self, level: &Level, column: i64, row: i64) -> [f32; 4] {
        let border = i64::from(level.looks().border);
        let row = if self.line { 0 } else { row.saturating_add(border) };
        let (Ok(column), Ok(row)) = (u32::try_from(column.saturating_add(border)), u32::try_from(row)) else { return self.params.border };
        level.drawn(self.palette, column, row).absent(Absent::PastEnd, self.params.border)
    }

    /// 段 `level` の座標 `s`・`t` の色。`mixed` なら周りの四つを混ぜる。
    ///
    /// # 契約
    /// - 後: 四つの割合の積を、右下・左下・左上・右上の順に足した色 @test(sake-gl texture::cloth::tests::texels_wrap_at_the_sides)
    pub(super) fn on(&self, level: &Level, mixed: bool, s: f32, t: f32) -> [f32; 4] {
        let ([wide, high], [across, up]) = (level.looks().inner(), self.params.wrap);
        if !mixed {
            return self.texel(level, nearest(s, wide, across), if self.line { 0 } else { nearest(t, high, up) });
        }
        let (left, right, a) = between(s, wide, across);
        let (low, high, b) = if self.line { (0, 0, 0.0) } else { between(t, high, up) };
        let part = |column: i64, row: i64, weight: f32| self.texel(level, column, row).map(|part| weight * part);
        let below = zip(part(right, low, (1.0 - b) * a), part(left, low, (1.0 - b) * (1.0 - a)), |x, y| x + y);
        zip(zip(below, part(left, high, (1.0 - a) * b), |x, y| x + y), part(right, high, b * a), |x, y| x + y)
    }

    /// 番号 `at` の段。
    ///
    /// # 契約
    /// - 後: 0 以下なら初めの段、段が足りなければ最後の段 @test(sake-gl texture::cloth::tests::shrunk_images_come_from_their_levels)
    fn level(&self, at: i64) -> &Level {
        let (mut found, mut left) = (self.first, at);
        for level in &self.rest {
            if left <= 0 {
                break;
            }
            (found, left) = (*level, left.saturating_sub(1));
        }
        found
    }

    /// 座標 `s`・`t` の色。`rate` は一画素あたりの画素の数の二乗。
    ///
    /// # 契約
    /// - 後: `rate` が境目 (1。広げるときだけ四つを混ぜ、一つの段を使うなら 2) までなら広げ方、越えれば縮め方の色 @test(sake-gl texture::cloth::tests::shrunk_images_come_from_their_levels)
    #[must_use]
    pub fn sample(&self, s: f32, t: f32, rate: f32) -> [f32; 4] {
        let (grown, (step, mixed)) = (self.params.grow == Grow::Linear, self.params.shrink.step());
        let edge = if grown && step == Step::One { 2.0 } else { 1.0 };
        if !self.depends_on_rate() || rate <= edge {
            return self.on(self.first, grown, s, t);
        }
        let at = depth(rate);
        match step {
            Step::First => self.on(self.first, mixed, s, t),
            // 半分より少し小さい数を足して丸める。
            Step::One => self.on(if at <= 0.5 { self.first } else { self.level(cut(at + f32::from_bits(0x3eff_f972))) }, mixed, s, t),
            Step::Two => {
                let low = cut(at).max(0);
                let (low, high) = (self.level(low), self.level(low.saturating_add(1)));
                if core::ptr::eq(low, high) {
                    return self.on(low, mixed, s, t);
                }
                let part = at - at.floor();
                zip(self.on(low, mixed, s, t), self.on(high, mixed, s, t), |low, high| low * (1.0 - part) + high * part)
            }
        }
    }
}
