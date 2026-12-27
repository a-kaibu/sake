//! `ImageAttributes` の折り返し指定で、絵の外の画素をどこから拾うか。

#[cfg(test)]
mod tests;

use sake_save::Save;

/// 絵の外の画素の拾い方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Wrap {
    /// 塗り方の番号 (`WrapMode`)。4 より大きい番号は 0 (繰り返し) と同じ (guest/gdipwm.golden)。
    pub mode: u32,
    /// 番号が 4 (Clamp) のときの外の色。
    pub color: u32,
}

/// X を反転する番号と、両方を反転する番号。
const FLIP_X: [u32; 2] = [1, 3];
/// Y を反転する番号と、両方を反転する番号。
const FLIP_Y: [u32; 2] = [2, 3];
/// 外を一色にする番号。
const CLAMP: u32 = 4;

/// 長さ `length` の並びを繰り返すときの位置。`mirrored` なら一つおきに逆順。長さが 0 なら `None`。
fn folded(at: i64, length: u32, mirrored: bool) -> Option<u32> {
    let length = i64::from(length);
    let period = if mirrored { length.checked_mul(2)? } else { length };
    let within = at.checked_rem_euclid(period)?;
    let index = if within < length { within } else { period.checked_sub(within)?.checked_sub(1)? };
    u32::try_from(index).ok()
}

impl Wrap {
    /// 外を塗る色。外を絵から拾うなら `None`。
    #[must_use]
    pub const fn outside(self) -> Option<u32> {
        if self.mode == CLAMP { Some(self.color) } else { None }
    }

    /// 幅 `width` の絵の列 `at` が拾う列。外を一色にするとき、外なら `None`。
    #[must_use]
    pub fn column(self, at: i64, width: u32) -> Option<u32> {
        self.along(at, width, FLIP_X.contains(&self.mode))
    }

    /// 高さ `height` の絵の行 `at` が拾う行。外を一色にするとき、外なら `None`。
    #[must_use]
    pub fn row(self, at: i64, height: u32) -> Option<u32> {
        self.along(at, height, FLIP_Y.contains(&self.mode))
    }

    fn along(self, at: i64, length: u32, mirrored: bool) -> Option<u32> {
        if self.mode == CLAMP { u32::try_from(at).ok().filter(|at| *at < length) } else { folded(at, length, mirrored) }
    }
}
