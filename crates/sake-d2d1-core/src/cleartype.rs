//! ClearType の字の画素を混ぜる重みと、混ぜ方。
//!
//! Windows の Direct2D は、字の色と不透明度ごとに、濃さ 0 から 255 の重みの表を CPU で作る。規則は実機の d2d1.dll の観察から
//! 書き起こし、CI の Windows の画素 (guest/d2dtextbig.golden) と照らした:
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

/// コントラストの強調 (描画パラメータの既定)。
const CONTRAST: Real = Real::of(0.5);
/// ガンマ 1.8 の補正の係数 (g0 は × 65536 / 65025、g1 と g3 は × 256 / 255)。
const RATIOS: [Real; 4] = [Real::of(0.1469), Real::of(-0.8911), Real::of(1.4644), Real::of(-0.3234)];

/// 字の一つの色の、濃さごとの重み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Weights {
    /// 混ぜる色 (8 ビット、赤・緑・青)。
    ink: [u8; 3],
    /// 濃さ a ごとの、赤・緑・青の重み。
    table: Box<[[u8; 3]; 256]>,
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
fn corrected(c: u8) -> [i32; 2] {
    let [g0, g1, g2, g3] = RATIOS;
    let [wide, narrow] = [Real::of(65536.0) / Real::of(65025.0), Real::of(256.0) / Real::of(255.0)];
    let [g0, g1, g2, g3] = [g0 * wide, g1 * narrow, g2 * wide, g3 * narrow];
    let x = Real::from_int(i32::from(c)) / Real::of(255.0);
    let w = x * (Real::ONE - x);
    let plain = rounded(Real::of(255.0) * (x + w * (g1 * x + g3)));
    let tinted = rounded(Real::of(255.0) * w * (g0 * x + g2));
    [plain, tinted]
}

impl Weights {
    /// 字の色 `ink` (赤・緑・青、0 から 1) と不透明度 `opacity` の重み。
    ///
    /// # 契約
    /// - 後: 上の規則の重み。濃さ 0 の重みは 0、不透明度 1 の濃さ 255 の重みは 255 @test(sake-d2d1-core cleartype::tests)
    ///
    /// 篩型で絞らない: 色はどの値でも (丸めて収めるだけ)
    #[must_use]
    pub fn of(ink: [Real; 3], opacity: Real) -> Weights {
        let [red, green, blue] = ink;
        let lightness = red * Real::of(0.30) + green * Real::of(0.59) + blue * Real::of(0.11);
        let dim = (Real::of(3.0) - Real::of(4.0) * lightness).larger(Real::ZERO).smaller(Real::ONE);
        let k = CONTRAST * dim;
        let scaled = ink.map(|value| value * Real::of(255.0));
        let shades = scaled.map(|value| byte(rounded(value)));
        let mut table = Box::new([[0u8; 3]; 256]);
        for (a, entry) in (0..=u8::MAX).zip(table.iter_mut()) {
            let [plain, tinted] = corrected(contrasted(a, k));
            *entry = shades.map(|shade| {
                let value = byte(plain.saturating_add(tinted.saturating_mul(i32::from(shade)) >> 8));
                byte(rounded(Real::from_int(i32::from(value)) * opacity))
            });
        }
        Weights { ink: scaled.map(|value| byte(even(value))), table }
    }

    /// 画素に混ぜる色 (8 ビット、赤・緑・青)。
    ///
    /// # 契約
    /// - 後: 色 × 255 をちょうど半分は偶数へ丸めた値 @test(sake-d2d1-core cleartype::tests)
    #[must_use]
    pub const fn ink(&self) -> [u8; 3] {
        self.ink
    }

    /// 三色の濃さ `levels` の重み。
    ///
    /// # 契約
    /// - 後: 色ごとの、濃さの表の値 @test(sake-d2d1-core cleartype::tests)
    ///
    /// 篩型で絞らない: 濃さはどの値でも (表を引くだけ)
    #[must_use]
    pub fn weigh(&self, levels: [u8; 3]) -> [u8; 3] {
        core::array::from_fn(|channel| {
            let level = levels.get(channel).copied().unwrap_or_default();
            self.table.get(usize::from(level)).and_then(|entry| entry.get(channel)).copied().unwrap_or_default()
        })
    }
}
