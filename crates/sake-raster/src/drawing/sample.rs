//! テクスチャの標本: 座標の平面、繰り返しと端の止め方、点と線形の混ぜ。
//!
//! CI の Windows の描画装置 (Microsoft Basic Render Driver) の規則 (guest/d3d9coord.golden・d3d9point.golden の全ての画素と、guest/d3d9draw.golden
//! の面の全体のハッシュと一致):
//! - 座標は頂点でテクセルの単位にしてから、三頂点の平面を単精度で求め、画素の中心の 0.5 を足した位置で読む。計算の順も
//!   規則の内で、画素の端数の丸めがこの順で決まる。
//! - 線形の標本は、座標から 0.5 を引いて 1/32 テクセルへ切り捨て、四つのテクセルをその重みで正確に混ぜた値の
//!   1/128 より小さい端数を捨てる。その後の計算は 1 を全てとする単精度。
//! - 点の標本は、座標を 1/64 テクセルへ丸めてから切り捨てる (大きさが 2 の冪のテクスチャ)。
//! - 線形の標本の混ぜは元の形式で違う ([`Mixing`]、guest/d3d9format.golden の全ての画素と一致): DXT は重みを掛けた和の 8 ビットより小さい
//!   端数を捨て、16 ビットの色は段を一番大きい値で割った単精度を、縦の二組を混ぜてから横に混ぜる。

mod state;

pub use self::state::{Address, Filter, Mixing, Sheet};

use std::rc::Rc;

use super::raster::{Channels, shares};
use sake_mem::guest::host_len;
use crate::division::floor_div;
use crate::single::trunc_i32;
use crate::fixed3d::bilinear;
use sake_num::{Absent, Clamped, OrAbsent as _};

/// 線形の標本の、1 テクセルの分け方。
const STEPS: i32 = 32;

/// 標本するテクスチャの段。
#[derive(Clone, Copy, Debug)]
pub(super) struct Texture<'a> {
    /// 幅。
    pub(super) width: u16,
    /// 高さ。
    pub(super) height: u16,
    /// 行の詰まった青・緑・赤・アルファのテクセル。
    pub(super) texels: &'a [Channels<u8>],
    /// アルファを持つ形式か。持たなければ 255 として読む。
    pub(super) alpha: bool,
    /// 横と縦の外の扱い。
    pub(super) address: [Address; 2],
    /// 標本の取り方。
    pub(super) filter: Filter,
    /// 線形の標本の混ぜ方。
    pub(super) mixing: Mixing,
}

/// 単精度の値の床。
fn floor(value: f32) -> i32 {
    // 負でない値の床は小数部を除くだけで、数学の関数の呼び出しが要らない。
    if value >= 0.0 { trunc_i32(value) } else { trunc_i32(value.floor()) }
}

/// 線形の標本の 1/128 を単位とする値 `value` の割合 (1 が全て)。
///
/// 128 × 255 で割る代わりに、自分の 1/255 を単精度で足して 2^15 で割る。割り算とは一部の値で最後の桁が違い、その違いが混ぜた後の
/// 丸めに現れる (guest/d3d9alpha.golden)。
///
/// # 契約
/// - 前: `value` は 128 × 255 まで @caller
/// - 後: 端数の無い値 (128 の倍数) は [`shares`] と同じ @test(whole_texels_have_the_share_of_their_byte) @test(sake::guests d3d9alpha::the_default_host_matches_windows)
pub(crate) fn mixed_share(value: u16) -> f32 {
    let value = f32::from(value);
    (value + value * (1.0 / 255.0)) / 32_768.0
}

/// `whole` のうちの `part` の割合。
///
/// # 契約
/// - 前: どちらも 16 ビットに収まる @caller
/// - 後: 単精度の商 @test(sake::guests d3d9format::the_default_host_matches_windows)
fn share_of(part: u32, whole: u32) -> f32 {
    let small = |value: u32| f32::from(u16::clamped(value));
    small(part) / small(whole)
}

/// 一番大きい値が `most` の段を 8 ビットに広げた値 `value` の、元の段の割合。
///
/// # 契約
/// - 前: `most` は 1 以上 63 以下 @caller
/// - 後: 広げる前の段の値を `most` で割った単精度の値 @test(expanded_levels_return_their_shares) @test(sake::guests d3d9format::the_default_host_matches_windows)
fn level(value: u8, most: u8) -> f32 {
    let step = u32::from(value).saturating_mul(u32::from(most)).saturating_add(127).saturating_div(255);
    share_of(step, u32::from(most))
}

impl Texture<'_> {
    /// 線形の標本の座標 `at` の、前のテクセルの番号と、次のテクセルの重み ([`STEPS`] が全て)。
    ///
    /// # 契約
    /// - 後: 座標から 0.5 を引いて 1/[`STEPS`] へ切り捨てた値の整数の部分と端数 @test(sake::guests d3d9coord::the_default_host_matches_windows)
    fn step(at: f32) -> (i32, i32) {
        let step = floor((at - 0.5) * 32.0);
        (floor_div(step, STEPS), step.rem_euclid(STEPS))
    }

    /// 横か縦の座標 `at` の標本が、隣を混ぜずに一つの番号だけを読むなら、長さ `len` の内へ `address` で写したその番号。
    ///
    /// # 契約
    /// - 拒む: 隣のテクセルを混ぜるなら `None`
    /// - 後: [`Texture::sample`] の読む番号と同じ @test(sake::guests d3d9frame::the_default_host_matches_windows) @test(sake::guests d3d9coord::the_default_host_matches_windows)
    fn alone(&self, at: f32, len: u16, address: Address) -> Option<usize> {
        let index = match self.filter {
            Filter::Point => floor((at * 64.0 + 0.5).floor() / 64.0),
            Filter::Linear => match Self::step(at) {
                (index, 0) => index,
                (_, _) => return None,
            },
        };
        Some(host_len(address.index(index, i32::from(len)).unsigned_abs()))
    }

    /// 縦の座標 `v` の標本が一つの行だけを読むなら、その行の全てのテクセル。
    ///
    /// # 契約
    /// - 拒む: 隣の行を混ぜるなら `None`
    /// - 後: 幅の数のテクセル @test(sake::guests d3d9frame::the_default_host_matches_windows)
    pub(super) fn line(&self, v: f32) -> Option<&[Channels<u8>]> {
        let [_, down] = self.address;
        let row = self.alone(v, self.height, down)?;
        self.texels.chunks_exact(host_len(u32::from(self.width)).max(1)).nth(row)
    }

    /// 横の座標 `u` の標本が一つの列だけを読むなら、その列の番号。
    ///
    /// # 契約
    /// - 拒む: 隣の列を混ぜるなら `None`
    /// - 後: 幅より小さい番号 @test(sake::guests d3d9frame::the_default_host_matches_windows)
    pub(super) fn column(&self, u: f32) -> Option<usize> {
        let [across, _] = self.address;
        self.alone(u, self.width, across)
    }

    /// テクセル `texel` の色。
    ///
    /// # 契約
    /// - 後: アルファの無い形式のアルファは 255 @test(sake::guests d3d9draw::the_default_host_matches_windows)
    pub(super) const fn color(&self, [blue, green, red, alpha]: Channels<u8>) -> Channels<u8> {
        [blue, green, red, if self.alpha { alpha } else { u8::MAX }]
    }

    /// テクセルの単位の座標 (`u`, `v`) の標本 (1 が全て)。
    ///
    /// # 契約
    /// - 前: 点の標本なら幅と高さは 2 の冪 @caller
    /// - 後: 冒頭の規則の色 @test(sake::guests d3d9coord::the_default_host_matches_windows) @test(sake::guests d3d9draw::the_default_host_matches_windows)
    pub(super) fn sample(&self, u: f32, v: f32) -> Channels<f32> {
        if let (Some(line), Some(column)) = (self.line(v), self.column(u)) {
            return shares(self.color(line.get(column).copied().absent_default(Absent::PastEnd)));
        }
        let ((left, x), (top, y)) = (Self::step(u), Self::step(v));
        let (right, bottom) = (left.saturating_add(1), top.saturating_add(1));
        if let Mixing::Levels(most) = self.mixing {
            let [across, down] = [x, y].map(|weight| share_of(weight.unsigned_abs(), STEPS.unsigned_abs()));
            let [near, next, under, last] = [(left, top), (right, top), (left, bottom), (right, bottom)].map(|(column, row)| {
                let mut lanes = [0.0; 4];
                for ((lane, value), most) in lanes.iter_mut().zip(self.texel(column, row)).zip(most) {
                    *lane = level(value, most);
                }
                lanes
            });
            return bilinear([near, next, under, last], [across, down]);
        }
        let weights = [x, y].map(|next| [STEPS.abs_diff(next), next.unsigned_abs()]);
        let [[near, far], [above, below]] = weights;
        // 四つとも内なら番号を一度だけ求めて二行から読み、端に掛かる時だけ一つずつ内へ写す。
        let [one, two, three, four] = match self.square(left, top) {
            Some(square) => square,
            None => [self.texel(left, top), self.texel(right, top), self.texel(left, bottom), self.texel(right, bottom)],
        };
        let mut parts = [0u32; 4];
        for (texel, weight) in [
            (one, near.saturating_mul(above)),
            (two, far.saturating_mul(above)),
            (three, near.saturating_mul(below)),
            (four, far.saturating_mul(below)),
        ] {
            for (part, value) in parts.iter_mut().zip(texel) {
                *part = part.saturating_add(weight.saturating_mul(u32::from(value)));
            }
        }
        // 重みの和は 1024 で、1/128 より小さい端数は残らない。残る値は 128 × 255 までなので 16 ビットに収まる。
        let fine = self.mixing == Mixing::Fine;
        parts.map(|part| {
            let part = if fine { part.saturating_div(8) } else { part.saturating_div(1024).saturating_mul(128) };
            let [low, high, ..] = part.to_le_bytes();
            mixed_share(u16::from_le_bytes([low, high]))
        })
    }

    /// 番号 (`left`, `top`) を左上の角とする四つのテクセル (左上・右上・左下・右下の順)。
    ///
    /// # 契約
    /// - 拒む: 四つのどれかがテクスチャの外なら `None`
    /// - 後: 四つの番号の [`Texture::texel`] と同じ値 @test(a_square_inside_the_texture_holds_its_four_texels)
    fn square(&self, left: i32, top: i32) -> Option<[Channels<u8>; 4]> {
        let (width, height) = (usize::from(self.width), usize::from(self.height));
        let (left, top) = (usize::try_from(left).ok()?, usize::try_from(top).ok()?);
        if left.saturating_add(1) >= width || top.saturating_add(1) >= height {
            return None;
        }
        let at = top.saturating_mul(width).saturating_add(left);
        let &[one, two] = self.texels.get(at..)?.first_chunk()?;
        let &[three, four] = self.texels.get(at.saturating_add(width)..)?.first_chunk()?;
        Some([self.color(one), self.color(two), self.color(three), self.color(four)])
    }

    /// 番号 (`column`, `row`) のテクセル。
    ///
    /// # 契約
    /// - 後: 外の番号は [`Address::index`] で内へ写したテクセル。アルファの無い形式のアルファは 255 @test(sake::guests d3d9draw::the_default_host_matches_windows)
    fn texel(&self, column: i32, row: i32) -> Channels<u8> {
        let [across, down] = self.address;
        let column = across.index(column, i32::from(self.width));
        let row = down.index(row, i32::from(self.height));
        let at = row.saturating_mul(i32::from(self.width)).saturating_add(column);
        self.color(self.texels.get(host_len(at.unsigned_abs())).copied().absent_default(Absent::PastEnd))
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::super::raster::shares;
    use super::{Address, Filter, Mixing, Texture, level, mixed_share};

    /// 四つとも内の角は、一つずつ読んだ四つと同じ。外に掛かる角は `None`。
    #[test]
    fn a_square_inside_the_texture_holds_its_four_texels() {
        let texels: Vec<[u8; 4]> = (0..12).map(|at| [at, at + 1, at + 2, at + 3]).collect();
        for alpha in [false, true] {
            let texture = Texture { width: 4, height: 3, texels: &texels, alpha, address: [Address::Wrap; 2], filter: Filter::Linear, mixing: Mixing::Fine };
            for left in -2..5 {
                for top in -2..4 {
                    let inside = (0..3).contains(&left) && (0..2).contains(&top);
                    let four = [texture.texel(left, top), texture.texel(left + 1, top), texture.texel(left, top + 1), texture.texel(left + 1, top + 1)];
                    assert_eq!(texture.square(left, top), inside.then_some(four), "{left},{top}");
                }
            }
        }
    }

    /// 段の値を 8 ビットに広げて戻すと、同じ割合。
    #[test]
    fn expanded_levels_return_their_shares() {
        for most in [1u8, 15, 31, 63] {
            for step in 0..=most {
                let wide = (u16::from(step) * 255 + u16::from(most) / 2) / u16::from(most);
                let found = level(u8::try_from(wide).unwrap(), most);
                assert_eq!(found.to_bits(), (f32::from(step) / f32::from(most)).to_bits(), "{step}/{most}");
            }
        }
    }

    /// 端数の無い値の割合は、バイトを 255 で割った割合と全て同じ。
    #[test]
    fn whole_texels_have_the_share_of_their_byte() {
        for byte in 0..=u8::MAX {
            assert_eq!([mixed_share(u16::from(byte) * 128); 4], shares([byte; 4]), "{byte}");
        }
        // 割り算とは最後の桁の違う値。
        assert_eq!(mixed_share(16_766).to_bits(), (16_766.0f32 / 32_640.0).to_bits() + 1);
    }
}
