//! 字の画素を、色ごとの重みで下地に混ぜる命令。
//!
//! 重みの出し方は呼ぶ側が持つ (Direct2D は `sake_d2d1_core::cleartype`)。

use sake_save::Save;

use super::image::{Area, Image};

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
}

impl Letters {
    /// 色 `ink` の、まだ画素の無い字の並び。
    ///
    /// # 契約
    /// - 後: 画素が無い @test(sake-vector letters::tests)
    #[must_use]
    pub const fn new(ink: [u8; 3]) -> Letters {
        Letters { ink, dots: Vec::new() }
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

    /// `image` の画素に重ねる。色ごとに 下地 + (字の色 - 下地) × 重み / 255 に最も近い整数で、透けは下地のまま。
    ///
    /// # 契約
    /// - 後: 上の式の画素 @test(sake-vector letters::tests)
    /// - 変える: image
    pub fn lay(&self, image: &mut Image) {
        for Dot { at: [x, y], weights } in self.dots.iter().copied() {
            if let Some([blue, green, red, alpha]) = image.color(x, y) {
                let [ink_red, ink_green, ink_blue] = self.ink;
                let [by_red, by_green, by_blue] = weights;
                image.paint(x, y, [mixed(blue, ink_blue, by_blue), mixed(green, ink_green, by_green), mixed(red, ink_red, by_red), alpha]);
            }
        }
    }
}

/// `under` + (`ink` - `under`) × `weight` / 255 に最も近い整数。
fn mixed(under: u8, ink: u8, weight: u8) -> u8 {
    let [under, ink, weight] = [under, ink, weight].map(u32::from);
    let sum = under.saturating_mul(255u32.saturating_sub(weight)).saturating_add(ink.saturating_mul(weight));
    let [mixed, ..] = (sum.saturating_add(127) / 255).to_le_bytes();
    mixed
}
