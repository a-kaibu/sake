//! 裏の面と寸法の違う窓へ伸ばして出すときの画素。
//!
//! 実機 (CI の Windows、guest/d3d11stretch.golden): 写す出し方は画素の中心が当たる一番近い画素。順に入れ替える出し方は
//! 線形の補間で、読む座標は 1/256 に丸め、先に縦の二組を混ぜて 8 ビットに丸めてから、横に混ぜて丸める。

use core::num::TryFromIntError;

use sake_num::{Absent, OrAbsent, host_len};
use sake_save::Save;

use super::PIXEL;
use crate::geom::Size;

#[cfg(test)]
mod tests;

/// 読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Filter {
    /// 一番近い画素。
    Nearest,
    /// 隣り合う画素の線形の補間。
    Linear,
}

/// 寸法 `from` の画素を寸法 `to` へ伸ばす指定。
#[derive(Clone, Copy, Debug, Save)]
pub struct Stretch {
    /// 元の幅と高さ。
    pub from: Size<u32>,
    /// 先の幅と高さ。
    pub to: Size<u32>,
    /// 読み方。
    pub filter: Filter,
}

/// 一つの軸の読む二つの画素と、後の方の重み (256 分の)。
#[derive(Clone, Copy, Debug)]
struct Tap {
    near: usize,
    far: usize,
    weight: u32,
}

/// 長さ `from` を `to` へ伸ばすときの、先の `at` 番の読み方。長さはどちらも 0 でない。
fn tap(filter: Filter, at: u32, [from, to]: [u32; 2]) -> Tap {
    let (at, from, to) = (i64::from(at), i64::from(from), i64::from(to));
    // 先の画素の中心 (at + 1/2) が当たる元の位置を、256 分の 1 画素で。
    let centre = at.saturating_mul(2).saturating_add(1).saturating_mul(from);
    let doubled = to.saturating_mul(2);
    // 0 から `from - 1` に収めた番号は usize で表せる。
    let clamped = |index: i64| match usize::try_from(index.clamp(0, from.saturating_sub(1))) {
        Ok(index) => index,
        Err(TryFromIntError { .. }) => 0,
    };
    match filter {
        Filter::Nearest => {
            let index = clamped(centre.checked_div(doubled).absent(Absent::DividedByZero, 0));
            Tap { near: index, far: index, weight: 0 }
        }
        Filter::Linear => {
            // 丸めた (中心の位置 - 1/2) * 256。負にもなるので床の割り算。
            let scaled = centre.saturating_mul(256).saturating_add(to).saturating_sub(to.saturating_mul(256));
            let position = scaled.checked_div_euclid(doubled).absent(Absent::DividedByZero, 0);
            let index = position.div_euclid(256);
            let weight = match u32::try_from(position.rem_euclid(256)) {
                Ok(weight) => weight,
                Err(TryFromIntError { .. }) => 0,
            };
            Tap { near: clamped(index), far: clamped(index.saturating_add(1)), weight }
        }
    }
}

/// `near` と `far` を `weight` / 256 で混ぜて丸める。
fn mix(near: u8, far: u8, weight: u32) -> u8 {
    let sum = u32::from(near).saturating_mul(256u32.saturating_sub(weight)).saturating_add(u32::from(far).saturating_mul(weight)).saturating_add(128);
    sum.to_le_bytes()[1]
}

impl Stretch {
    /// 伸ばした後の画素のバイト数。
    ///
    /// # 契約
    /// - 後: 先の幅と高さの積の画素の分 @test(sake_raster::shown::stretch::tests::every_pixel_comes_from_the_source)
    #[must_use]
    pub fn bytes(self) -> usize {
        host_len(self.to.width).saturating_mul(host_len(self.to.height)).saturating_mul(PIXEL)
    }

    /// 元の画素の並び `source` を伸ばす。
    ///
    /// # 契約
    /// - 後: 先の寸法の画素。元の寸法が先と同じなら `source` のまま。元の足りない所は 0 @test(sake_raster::shown::stretch::tests::every_pixel_comes_from_the_source)
    #[must_use]
    pub fn apply(self, source: &[u8]) -> Vec<u8> {
        let Stretch { from, to, filter } = self;
        let pixel = |x: usize, y: usize| -> [u8; PIXEL] {
            let start = y.saturating_mul(host_len(from.width)).saturating_add(x).saturating_mul(PIXEL);
            source.get(start..).and_then(|rest| rest.first_chunk()).copied().absent(Absent::PastEnd, [0; PIXEL])
        };
        let across: Vec<Tap> = (0..to.width).map(|x| tap(filter, x, [from.width, to.width])).collect();
        let mut shown = Vec::with_capacity(self.bytes());
        for y in 0..to.height {
            let down = tap(filter, y, [from.height, to.height]);
            for x in &across {
                let [top_left, top_right, bottom_left, bottom_right] = [pixel(x.near, down.near), pixel(x.far, down.near), pixel(x.near, down.far), pixel(x.far, down.far)];
                let mut mixed = [0; PIXEL];
                for (channel, out) in mixed.iter_mut().enumerate() {
                    let at = |corner: [u8; PIXEL]| corner.get(channel).copied().absent(Absent::PastEnd, 0);
                    let left = mix(at(top_left), at(bottom_left), down.weight);
                    let right = mix(at(top_right), at(bottom_right), down.weight);
                    *out = mix(left, right, x.weight);
                }
                shown.extend_from_slice(&mixed);
            }
        }
        shown
    }
}
