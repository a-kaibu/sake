//! `ImageAttributes` の色のキーと色の行列を、絵の画素に掛ける計算。

#[cfg(test)]
mod tests;

use sake_save::Save;
use sake_vector::real::Real;

/// 5×5 の色の行列。行が入力の R・G・B・A と 1、列が出力の R・G・B・A と使わない欄。
pub type Matrix5 = [Real; 25];

/// 灰色の画素 (R・G・B が同じ) の扱い。
#[derive(Clone, Copy, Debug)]
pub enum Grays<'a> {
    /// 他の画素と同じ行列を掛ける。
    Matrix,
    /// そのまま残す。
    Kept,
    /// 灰色用の行列を、不透明度を 255 とした色に掛ける。
    Other(&'a Matrix5),
}

/// 画素の色の変え方。
#[derive(Clone, Copy, Debug)]
pub struct Recolor<'a> {
    /// 掛ける行列。
    pub matrix: &'a Matrix5,
    /// 灰色の画素の扱い。
    pub grays: Grays<'a>,
}

impl Recolor<'_> {
    /// 不透明度を掛けていない 32 ビットの色 `pixel` を変えた色。出力の成分は、行列の列と入力の成分 (行 4 は 255 倍) の積を
    /// 順に単精度で足し、0 から 255 に収めて四捨五入する (guest/gdipia.golden)。
    #[must_use]
    pub fn apply(self, pixel: u32) -> u32 {
        let [blue, green, red, alpha] = pixel.to_le_bytes();
        let gray = red == green && green == blue;
        let (matrix, alpha) = match self.grays {
            Grays::Kept if gray => return pixel,
            // 灰色用の行列は、元の不透明度を見ない (guest/gdipia.golden)。
            Grays::Other(other) if gray => (other, u8::MAX),
            Grays::Matrix | Grays::Kept | Grays::Other(_) => (self.matrix, alpha),
        };
        let input = [red, green, blue, alpha, u8::MAX].map(|value| Real::from_int(i32::from(value)));
        let mut sums = [Real::ZERO; 4];
        for (row, value) in matrix.as_chunks::<5>().0.iter().zip(input) {
            for (sum, entry) in sums.iter_mut().zip(row) {
                *sum = *sum + *entry * value;
            }
        }
        let [red, green, blue, alpha] = sums.map(channel);
        u32::from_le_bytes([blue, green, red, alpha])
    }
}

/// 色のキー。R・G・B がどれも `low` から `high` の中の画素を透明にする。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct ColorKey {
    /// 下の色 (不透明度は見ない)。
    #[save(1)]
    pub low: u32,
    /// 上の色 (不透明度は見ない)。
    #[save(2)]
    pub high: u32,
}

impl ColorKey {
    /// どの成分も下の色が上の色以下か。
    #[must_use]
    pub fn ordered(self) -> bool {
        self.low.to_le_bytes().iter().zip(self.high.to_le_bytes()).take(3).all(|(low, high)| *low <= high)
    }

    /// 不透明度を掛けていない色 `pixel` がキーの範囲なら、色を残して不透明度を 0 にした色 (guest/gdipck.golden)。
    #[must_use]
    pub fn keyed(self, pixel: u32) -> u32 {
        let within = pixel.to_le_bytes().iter().zip(self.low.to_le_bytes()).zip(self.high.to_le_bytes()).take(3).all(|((value, low), high)| (low..=high).contains(value));
        if within { pixel & 0x00ff_ffff } else { pixel }
    }
}

/// 和 `sum` を 0 から 255 に収めて四捨五入した成分。
fn channel(sum: Real) -> u8 {
    let held = sum.larger(Real::ZERO).smaller(Real::from_int(255));
    let floor = held.floored();
    let rounded = if (held - Real::from_int(floor)).below(Real::HALF) { floor } else { floor.saturating_add(1) };
    let [byte, ..] = rounded.to_le_bytes();
    byte
}
