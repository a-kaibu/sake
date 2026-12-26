//! 字の画素を、色ごとの重みで下地に混ぜる命令。
//!
//! 重みの出し方は呼ぶ側が持つ (Direct2D は `sake_d2d1_core::cleartype`)。

use sake_save::Save;

use super::image::{Area, Image};
use super::real::Real;

#[cfg(test)]
mod tests;

/// 字の一つの画素。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Dot {
    /// 横と縦の位置。
    #[save(1)]
    at: [u32; 2],
    /// 赤・緑・青の重み (255 で字の色)。
    #[save(2)]
    weights: [u8; 3],
}

/// 一色の字の並びの画素。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Letters {
    /// 字の色 (赤・緑・青)。
    #[save(1)]
    ink: [u8; 3],
    /// 重ねる順の画素。
    #[save(2)]
    dots: Vec<Dot>,
    /// 混ぜる色を 8 ビットに丸めないときの色 (赤・緑・青、0 から 255)。
    #[save(3, absent = None)]
    exact: Option<[Real; 3]>,
}

impl Letters {
    /// 色 `ink` の、まだ画素の無い字の並び。
    ///
    /// # 契約
    /// - 後: 画素が無い @test(sake-vector letters::tests)
    #[must_use]
    pub const fn new(ink: [u8; 3]) -> Letters {
        Letters { ink, dots: Vec::new(), exact: None }
    }

    /// 8 ビットに丸めない色 `ink` (赤・緑・青、0 から 255) の、まだ画素の無い字の並び。
    ///
    /// # 契約
    /// - 後: 画素が無い @test(sake-vector letters::tests)
    #[must_use]
    pub const fn unrounded(ink: [Real; 3]) -> Letters {
        Letters { ink: [0; 3], dots: Vec::new(), exact: Some(ink) }
    }

    /// 画素 `[x, y]` に重み `weights` の字を重ねる。描ける範囲 `area` の外と、重みの無い画素は残さない。
    ///
    /// # 契約
    /// - 後: 範囲の中の重みのある画素は、重ねた順の終わりにある @test(sake-vector letters::tests)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも (範囲と比べるだけ)
    pub fn add(&mut self, area: Area, [x, y]: [i64; 2], weights: [u8; 3]) {
        let (Ok(x), Ok(y)) = (u32::try_from(x), u32::try_from(y)) else { return };
        if weights != [0; 3] && x >= area.left && x < area.right && y >= area.top && y < area.bottom {
            self.dots.push(Dot { at: [x, y], weights });
        }
    }

    /// 画素が無いか。
    ///
    /// # 契約
    /// - 後: 画素が無ければ `true` @test(sake-vector letters::tests)
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.dots.is_empty()
    }

    /// `image` の画素に重ねる。色ごとに 下地 + (字の色 - 下地) × 重み / 255 に最も近い整数で、透けは下地のまま。丸めない色は単精度で混ぜる。
    ///
    /// # 契約
    /// - 後: 上の式の画素 @test(sake-vector letters::tests)
    /// - 変える: image
    pub fn lay(&self, image: &mut Image) {
        for Dot { at: [x, y], weights } in self.dots.iter().copied() {
            if let Some([blue, green, red, alpha]) = image.color(x, y) {
                let [ink_red, ink_green, ink_blue] = self.ink;
                let [by_red, by_green, by_blue] = weights;
                let painted = match self.exact {
                    None => [mixed(blue, ink_blue, by_blue), mixed(green, ink_green, by_green), mixed(red, ink_red, by_red)],
                    Some([exact_red, exact_green, exact_blue]) => [blended(blue, exact_blue, by_blue), blended(green, exact_green, by_green), blended(red, exact_red, by_red)],
                };
                let [new_blue, new_green, new_red] = painted;
                image.paint(x, y, [new_blue, new_green, new_red, alpha]);
            }
        }
    }
}

/// 色が画素ごとに違う字の一つの画素。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Stamped {
    /// 横と縦の位置。
    #[save(1)]
    at: [u32; 2],
    /// 重ねる色 (赤・緑・青。透けと重みを掛けた値)。
    #[save(2)]
    color: [u8; 3],
    /// 重ねる透け (赤・緑・青の順)。
    #[save(3)]
    alpha: [u8; 3],
}

/// 色が画素ごとに違う字の、一画素に重ねる値 (赤・緑・青の順)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cover {
    /// 色に透けと重みを掛けた値。
    pub color: [u8; 3],
    /// 透けに重みを掛けた値。
    pub alpha: [u8; 3],
}

/// 色が画素ごとに違う字の並びの画素。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Stamps {
    /// 重ねる順の画素。
    #[save(1)]
    dots: Vec<Stamped>,
}

impl Stamps {
    /// 画素 `[x, y]` に `cover` を重ねる。描ける範囲 `area` の外と、透けの無い画素は残さない。
    ///
    /// # 契約
    /// - 後: 範囲の中の透けのある画素は、重ねた順の終わりにある @test(sake-vector letters::tests)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも (範囲と比べるだけ)
    pub fn add(&mut self, area: Area, [x, y]: [i64; 2], Cover { color, alpha }: Cover) {
        let (Ok(x), Ok(y)) = (u32::try_from(x), u32::try_from(y)) else { return };
        if alpha != [0; 3] && x >= area.left && x < area.right && y >= area.top && y < area.bottom {
            self.dots.push(Stamped { at: [x, y], color, alpha });
        }
    }

    /// 画素が無いか。
    ///
    /// # 契約
    /// - 後: 画素が無ければ `true` @test(sake-vector letters::tests)
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.dots.is_empty()
    }

    /// `image` の画素に重ねる。色ごとに 色 + (((下地 × (255 - 透け) × 257) >> 8) + 128 >> 8) で、透けは下地のまま。
    ///
    /// # 契約
    /// - 後: 上の式の画素 @test(sake-vector letters::tests)
    /// - 変える: image
    pub fn lay(&self, image: &mut Image) {
        for Stamped { at: [x, y], color: [red, green, blue], alpha: [by_red, by_green, by_blue] } in self.dots.iter().copied() {
            if let Some([under_blue, under_green, under_red, alpha]) = image.color(x, y) {
                image.paint(x, y, [over(under_blue, blue, by_blue), over(under_green, green, by_green), over(under_red, red, by_red), alpha]);
            }
        }
    }
}

/// `color` を、透け `alpha` を残した下地 `under` に重ねた値。
fn over(under: u8, color: u8, alpha: u8) -> u8 {
    let [under, color, alpha] = [under, color, alpha].map(u32::from);
    let kept = under.saturating_mul(255u32.saturating_sub(alpha)).saturating_mul(257) >> 8;
    let [low, ..] = color.saturating_add(kept.saturating_add(128) >> 8).min(255).to_le_bytes();
    low
}

/// `under` + (`ink` - `under`) × `weight` / 255 に最も近い整数。
fn mixed(under: u8, ink: u8, weight: u8) -> u8 {
    let [under, ink, weight] = [under, ink, weight].map(u32::from);
    let sum = under.saturating_mul(255u32.saturating_sub(weight)).saturating_add(ink.saturating_mul(weight));
    let [mixed, ..] = (sum.saturating_add(127) / 255).to_le_bytes();
    mixed
}

/// `under` + (`ink` - `under`) × `weight` / 255 を単精度で出して、0.5 を足して切り下げた値。
fn blended(under: u8, ink: Real, weight: u8) -> u8 {
    let under = Real::from_int(i32::from(under));
    let value = under + (ink - under) * Real::from_int(i32::from(weight)) / Real::of(255.0);
    let [low, ..] = (value + Real::HALF).floored().clamp(0, 255).to_le_bytes();
    low
}
