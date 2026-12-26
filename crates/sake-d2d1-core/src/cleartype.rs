//! ClearType の字の画素を混ぜる重みと、混ぜ方。
//!
//! Windows の Direct2D は、字の色と不透明度ごとに、濃さ 0 から 255 の重みの表を CPU で作る (ここでは濃さごとに同じ式で出す)。規則は実機の d2d1.dll の観察から
//! 書き起こし、CI の Windows の画素 (guest/d2dtextbig.golden) と合う:
//!
//! 1. 字の色を 8 ビットにする (F = 色 × 255 を 0.5 を足して切り下げ)。
//! 2. コントラスト k は描画パラメータの 0.5 に、字の色の明るさで 3 - 4 × (0.30 R + 0.59 G + 0.11 B) (0 から 1) を掛ける。
//! 3. 濃さ a を C = (k + 1) x / (x k + 1) (x = a / 255) で 8 ビットに丸め、ガンマ 1.8 の係数で P(C) + (Q(C) × F >> 8) にする。
//! 4. 不透明度を掛けて 8 ビットの重み n に丸める。
//! 5. 画素は 下地 + (F' - 下地) × n / 255 を丸めた値 ([`sake_vector::letters`] が混ぜる)。F' は色 × 255 をちょうど半分は偶数へ丸めた値。
//!
//! 計算は単精度 ([`Real`])。

use sake_vector::real::Real;

#[cfg(test)]
mod tests;

/// ガンマ 1.0 から 2.2 の 0.1 刻みと、その補正の係数 (g0 は × 65536 / 65025、g1 と g3 は × 256 / 255)。DirectWrite の混ぜ方の表。
const GAMMAS: [(f32, [Real; 4]); 13] = [
    (1.0, [Real::ZERO, Real::ZERO, Real::ZERO, Real::ZERO]),
    (1.1, [Real::of(0.0166), Real::of(-0.0807), Real::of(0.2227), Real::of(-0.0751)]),
    (1.2, [Real::of(0.0350), Real::of(-0.1760), Real::of(0.4325), Real::of(-0.1370)]),
    (1.3, [Real::of(0.0543), Real::of(-0.2821), Real::of(0.6302), Real::of(-0.1876)]),
    (1.4, [Real::of(0.0739), Real::of(-0.3963), Real::of(0.8167), Real::of(-0.2287)]),
    (1.5, [Real::of(0.0933), Real::of(-0.5161), Real::of(0.9926), Real::of(-0.2616)]),
    (1.6, [Real::of(0.1121), Real::of(-0.6395), Real::of(1.1588), Real::of(-0.2877)]),
    (1.7, [Real::of(0.1300), Real::of(-0.7649), Real::of(1.3159), Real::of(-0.3080)]),
    (1.8, [Real::of(0.1469), Real::of(-0.8911), Real::of(1.4644), Real::of(-0.3234)]),
    (1.9, [Real::of(0.1627), Real::of(-1.0170), Real::of(1.6051), Real::of(-0.3347)]),
    (2.0, [Real::of(0.1773), Real::of(-1.1420), Real::of(1.7385), Real::of(-0.3426)]),
    (2.1, [Real::of(0.1908), Real::of(-1.2652), Real::of(1.8650), Real::of(-0.3476)]),
    (2.2, [Real::of(0.2031), Real::of(-1.3864), Real::of(1.9851), Real::of(-0.3501)]),
];

/// 重みを決める描画パラメータ (IDWriteRenderingParams のガンマとコントラスト)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tuning {
    /// ガンマの補正の係数。
    ratios: [Real; 4],
    /// コントラストの強調。
    contrast: Real,
}

impl Tuning {
    /// 描画パラメータの既定 (ガンマ 1.8、コントラスト 0.5)。
    pub const MACHINE: Tuning = Tuning { ratios: [Real::of(0.1469), Real::of(-0.8911), Real::of(1.4644), Real::of(-0.3234)], contrast: Real::of(0.5) };

    /// ガンマ `gamma` とコントラスト `contrast` の描画パラメータ。
    ///
    /// # 契約
    /// - 後: ガンマが表の 1.0 から 2.2 の 0.1 刻みのどれかならその係数、他は `None` @test(sake-d2d1-core cleartype::tests)
    ///
    /// 篩型で絞らない: どの値でも (表を引くだけ)
    #[must_use]
    pub fn new(gamma: Real, contrast: Real) -> Option<Tuning> {
        let &(_, ratios) = GAMMAS.iter().find(|(value, _)| gamma.equals(Real::of(*value)))?;
        Some(Tuning { ratios, contrast })
    }
}

/// 字の一つの色の重み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Weights {
    /// 混ぜる色 (8 ビット、赤・緑・青)。
    ink: [u8; 3],
    /// 字の色を 8 ビットにした F (赤・緑・青)。
    shades: [u8; 3],
    /// コントラストの強調 k。
    contrast: Real,
    /// ガンマの補正の係数。
    ratios: [Real; 4],
    /// 不透明度。
    opacity: Real,
}

/// 0 から 255 に収めた整数。
fn byte(value: i32) -> u8 {
    let [low, ..] = value.clamp(0, 255).to_le_bytes();
    low
}

/// 0.5 を足して切り下げた数。
fn rounded(value: Real) -> i32 {
    (value + Real::HALF).floored()
}

/// ちょうど半分は偶数の方へ丸めた数。
fn even(value: Real) -> i32 {
    let up = rounded(value);
    let tie = Real::from_int(up) - value;
    if tie.equals(Real::HALF) && up % 2 != 0 { up.saturating_sub(1) } else { up }
}

/// 濃さ `a` と強調 `k` の、8 ビットに丸めたコントラストの表の値。
fn contrasted(a: u8, k: Real) -> u8 {
    let x = Real::from_int(i32::from(a)) * (Real::ONE / Real::of(255.0));
    let value = (k + Real::ONE) * x / (x * k + Real::ONE);
    byte((value * Real::of(255.0) + Real::HALF).floored())
}

/// コントラストを掛けた値 `c` の、色に依らない重み P と、色 1 単位ごとの重み Q。
fn corrected(c: u8, [g0, g1, g2, g3]: [Real; 4]) -> [i32; 2] {
    let [wide, narrow] = [Real::of(65536.0) / Real::of(65025.0), Real::of(256.0) / Real::of(255.0)];
    let [g0, g1, g2, g3] = [g0 * wide, g1 * narrow, g2 * wide, g3 * narrow];
    let x = Real::from_int(i32::from(c)) / Real::of(255.0);
    let w = x * (Real::ONE - x);
    let plain = rounded(Real::of(255.0) * (x + w * (g1 * x + g3)));
    let tinted = rounded(Real::of(255.0) * w * (g0 * x + g2));
    [plain, tinted]
}

impl Weights {
    /// 描画パラメータ `tuning` の、字の色 `ink` (赤・緑・青、0 から 1) と不透明度 `opacity` の重み。
    ///
    /// # 契約
    /// - 後: 上の規則の重み。濃さ 0 の重みは 0、不透明度 1 の濃さ 255 の重みは 255 @test(sake-d2d1-core cleartype::tests)
    ///
    /// 篩型で絞らない: 色はどの値でも (丸めて収めるだけ)
    #[must_use]
    pub fn of(ink: [Real; 3], opacity: Real, tuning: Tuning) -> Weights {
        let [red, green, blue] = ink;
        let lightness = red * Real::of(0.30) + green * Real::of(0.59) + blue * Real::of(0.11);
        let dim = (Real::of(3.0) - Real::of(4.0) * lightness).larger(Real::ZERO).smaller(Real::ONE);
        let k = tuning.contrast * dim;
        let scaled = ink.map(|value| value * Real::of(255.0));
        let shades = scaled.map(|value| byte(rounded(value)));
        Weights { ink: scaled.map(|value| byte(even(value))), shades, contrast: k, ratios: tuning.ratios, opacity }
    }

    /// 灰色の文字の滑らかさの、字の色 `ink` (赤・緑・青、0 から 1) と不透明度 `opacity` の重み。
    ///
    /// 三色に同じ重みを使う: F は 8 ビットの色の (赤 + 2 緑 + 青) / 4、コントラストは字の色によらず 1、ガンマは 1.8。
    /// CI の Windows の画素 (guest/d2dgray.golden) と合う。
    ///
    /// # 契約
    /// - 後: 上の規則の重み @test(sake-d2d1-core cleartype::tests)
    ///
    /// 篩型で絞らない: 色はどの値でも (丸めて収めるだけ)
    #[must_use]
    pub fn gray(ink: [Real; 3], opacity: Real) -> Weights {
        let [red, green, blue] = ink.map(|value| i32::from(byte(rounded(value * Real::of(255.0)))));
        let shade = byte(red.saturating_add(green.saturating_mul(2)).saturating_add(blue) >> 2);
        let scaled = ink.map(|value| byte(even(value * Real::of(255.0))));
        Weights { ink: scaled, shades: [shade; 3], contrast: Real::ONE, ratios: Tuning::MACHINE.ratios, opacity }
    }

    /// 画素に混ぜる色 (8 ビット、赤・緑・青)。
    ///
    /// # 契約
    /// - 後: 色 × 255 をちょうど半分は偶数へ丸めた値 @test(sake-d2d1-core cleartype::tests)
    #[must_use]
    pub const fn ink(&self) -> [u8; 3] {
        self.ink
    }

    /// 横 4・縦 4 の標本のうち `count` 個が灯る画素の、灰色の滑らかさの重み。
    ///
    /// # 契約
    /// - 後: 濃さ (`count` × 255 + 8) / 16 を三色に使った [`Weights::weigh`] @test(sake-d2d1-core cleartype::tests)
    ///
    /// 篩型で絞らない: 数はどの値でも (16 を超えれば 16)
    #[must_use]
    pub fn weigh_samples(&self, count: u8) -> [u8; 3] {
        let level = byte((i32::from(count.min(16)).saturating_mul(255).saturating_add(8)) >> 4);
        self.weigh([level; 3])
    }

    /// 三色の濃さ `levels` の重み。
    ///
    /// # 契約
    /// - 後: 色ごとの、上の規則の重み @test(sake-d2d1-core cleartype::tests)
    ///
    /// 篩型で絞らない: 濃さはどの値でも (計算するだけ)
    #[must_use]
    pub fn weigh(&self, levels: [u8; 3]) -> [u8; 3] {
        let ([red, green, blue], [first, second, third]) = (levels, self.shades);
        [self.weight(red, first), self.weight(green, second), self.weight(blue, third)]
    }

    /// 濃さ `level` の、F が `shade` の色の重み。
    fn weight(&self, level: u8, shade: u8) -> u8 {
        let [plain, tinted] = corrected(contrasted(level, self.contrast), self.ratios);
        let value = byte(plain.saturating_add(tinted.saturating_mul(i32::from(shade)) >> 8));
        byte(rounded(Real::from_int(i32::from(value)) * self.opacity))
    }
}
