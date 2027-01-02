//! 一つの行の、縦の座標が変わらない線形の標本。縦の重みと二行を先に求め、画素ごとには横の座標だけを解く。

use super::*;
use super::super::raster::nearest_byte;

/// 色の一つの成分を置く、64 ビットの中の一区画の幅。重みの和 1024 倍の成分 (261,120 以下) が収まる。
const LANE: u32 = 21;

/// 青・緑・赤の区画のそれぞれの最下位のビット。
const ONES: u64 = 1 | 1 << LANE | 1 << (2 * LANE);

/// 青・緑・赤を区画に分けた 64 ビット。
fn lanes([blue, green, red, _]: Channels<u8>) -> u64 {
    u64::from(blue) | u64::from(green) << LANE | u64::from(red) << (2 * LANE)
}

/// 重み ([`STEPS`] の二乗が全て) を掛けて足した区画を、[`mixed_share`] を最も近いバイトにした値の画素にする。
///
/// # 契約
/// - 後: 区画ごとに、8 で割った値の 128 分の 1 を最も近い整数 (半分は偶数) にしたもの @test(the_lanes_round_like_the_shares)
const fn bytes(sum: u64) -> Channels<u8> {
    let eighths = (sum >> 3) & (ONES * 0x7FFF);
    let rounded = eighths.wrapping_add(ONES * 63).wrapping_add((eighths >> 7) & ONES) >> 7;
    let [blue, ..] = rounded.to_le_bytes();
    let [green, ..] = (rounded >> LANE).to_le_bytes();
    let [red, ..] = (rounded >> (2 * LANE)).to_le_bytes();
    [blue, green, red, 0]
}

/// 縦の座標 `v` の行の、線形の標本を読む二行。
#[derive(Clone, Copy, Debug)]
pub(in crate::drawing) struct Row<'a> {
    /// テクスチャ。
    texture: Texture<'a>,
    /// 縦の座標。
    v: f32,
    /// 上の行と下の行。
    rows: [&'a [Channels<u8>]; 2],
    /// 上の行と下の行の重み ([`STEPS`] が全て)。
    weights: [u32; 2],
}

impl<'a> Texture<'a> {
    /// 縦の座標 `v` の行の [`Row`]。
    ///
    /// # 契約
    /// - 拒む: 32 ビットの色の線形の標本でないか、二行のどちらかがテクスチャの外なら `None`
    /// - 後: `v` の標本の読む二行と、その重み @test(a_row_holds_the_colour_of_each_sample)
    pub(in crate::drawing) fn row(self, v: f32) -> Option<Row<'a>> {
        if self.filter != Filter::Linear || self.mixing != Mixing::Fine {
            return None;
        }
        let (top, below) = Self::step(v);
        let (width, top) = (usize::from(self.width), usize::try_from(top).ok()?);
        if width == 0 || top.saturating_add(1) >= usize::from(self.height) {
            return None;
        }
        let texels = self.texels.get(top.saturating_mul(width)..)?;
        let upper = texels.get(..width)?;
        let lower = texels.get(width..)?.get(..width)?;
        let below = below.unsigned_abs();
        Some(Row { texture: self, v, rows: [upper, lower], weights: [STEPS.unsigned_abs().saturating_sub(below), below] })
    }
}

impl Row<'_> {
    /// 横の座標 `u` の標本の青・緑・赤を 8 ビットにした画素。四つ目は 0。
    ///
    /// # 契約
    /// - 後: [`Texture::sample`] の色を最も近いバイトにしたもの @test(a_row_holds_the_colour_of_each_sample)
    pub(in crate::drawing) fn pixel(&self, u: f32) -> Channels<u8> {
        let (left, right_weight) = Texture::step(u);
        let inside = usize::try_from(left).ok().and_then(|left| {
            let [upper, lower] = self.rows;
            let &[one, two] = upper.get(left..)?.first_chunk()?;
            let &[three, four] = lower.get(left..)?.first_chunk()?;
            Some([one, two, three, four])
        });
        // 端に掛かる画素は、内へ写して読む一般の標本。
        let Some(texels) = inside else {
            let [blue, green, red, _] = self.texture.sample(u, self.v);
            return [nearest_byte(blue), nearest_byte(green), nearest_byte(red), 0];
        };
        let far = right_weight.unsigned_abs();
        let near = STEPS.unsigned_abs().saturating_sub(far);
        let [above, below] = self.weights;
        let weights = [near.saturating_mul(above), far.saturating_mul(above), near.saturating_mul(below), far.saturating_mul(below)];
        let mut sum = 0u64;
        for (texel, weight) in texels.into_iter().zip(weights) {
            sum = sum.wrapping_add(lanes(texel).wrapping_mul(u64::from(weight)));
        }
        bytes(sum)
    }
}

#[cfg(test)]
mod tests;
