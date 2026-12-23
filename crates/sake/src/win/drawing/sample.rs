//! テクスチャの標本: 座標の平面、繰り返しと端の止め方、点と線形の混ぜ。
//!
//! CI の Windows の描画装置 (Microsoft Basic Render Driver) の規則 (guest/d3d9coord.golden・d3d9point.golden の全ての画素と、guest/d3d9draw.golden
//! の面の全体のハッシュと一致):
//! - 座標は頂点でテクセルの単位にしてから、三頂点の平面を単精度で求め、画素の中心の 0.5 を足した位置で読む。計算の順も
//!   規則の内で、画素の端数の丸めがこの順で決まる。
//! - 線形の標本は、座標から 0.5 を引いて 1/32 テクセルへ切り捨て、四つのテクセルをその重みで正確に混ぜた値の
//!   1/128 より小さい端数を捨てる。その後の計算は 1 を全てとする単精度。
//! - 点の標本は、座標を 1/64 テクセルへ丸めてから切り捨てる (大きさが 2 の冪のテクスチャ)。

use std::rc::Rc;

use super::raster::{Channels, shares};
use crate::guest::host_len;
use crate::win::division::floor_div;
use crate::win::single::trunc_i32;

/// 線形の標本の、1 テクセルの分け方。
const STEPS: i32 = 32;

/// テクスチャの外の座標の扱い (D3DTEXTUREADDRESS)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Address {
    /// 繰り返す。
    Wrap,
    /// 端のテクセルで止める。
    Clamp,
}

impl Address {
    /// 長さ `len` の並びの、`index` 番のテクセルの番号。
    ///
    /// # 契約
    /// - 前: `len` は正 @caller
    /// - 後: 0 以上 `len` 未満で、内の番号は変わらない @test(sake::guests d3d9draw::the_default_host_matches_windows) @kani(d3d9_address_stays_inside)
    ///
    /// 篩型で絞らない: 番号はどの値でも (内へ写す)
    #[flux_rs::spec(fn(Self, i32, i32) -> i32)]
    pub(super) fn index(self, index: i32, len: i32) -> i32 {
        // 内の番号は割り算をせずに返す。
        if (0..len).contains(&index) {
            return index;
        }
        match self {
            Address::Wrap => index.checked_rem_euclid(len).unwrap_or(0),
            Address::Clamp => index.clamp(0, len.saturating_sub(1).max(0)),
        }
    }
}

/// 標本の取り方 (D3DTEXTUREFILTERTYPE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Filter {
    /// 一番近いテクセル。
    Point,
    /// 隣り合う四つのテクセルの混ぜ。
    Linear,
}

/// 描く命令が持つテクスチャ: その時の画素と、標本の取り方。
#[derive(Clone, Debug)]
pub(in crate::win) struct Sheet {
    /// 幅。
    pub(in crate::win) width: u16,
    /// 高さ。
    pub(in crate::win) height: u16,
    /// 行の詰まった青・緑・赤・アルファの画素。
    pub(in crate::win) texels: Rc<Vec<u8>>,
    /// アルファを持つ形式か。持たなければ 255 として読む。
    pub(in crate::win) alpha: bool,
    /// 横と縦の外の扱い。
    pub(in crate::win) address: [Address; 2],
    /// 標本の取り方。
    pub(in crate::win) filter: Filter,
}

impl Sheet {
    /// 標本の計算が読む形。
    ///
    /// # 契約
    /// - 後: 同じ大きさ・画素・取り方のテクスチャ @test(sake::guests d3d9draw::the_default_host_matches_windows)
    pub(super) fn texture(&self) -> Texture<'_> {
        Texture { width: self.width, height: self.height, texels: self.texels.as_chunks::<4>().0, alpha: self.alpha, address: self.address, filter: self.filter }
    }
}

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
}

/// 値 `values` を位置 `places` に持つ三頂点の平面。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::win) struct Plane {
    /// 位置 0 の値。
    constant: f32,
    /// 右へ 1 画素の変化。
    across: f32,
    /// 下へ 1 画素の変化。
    down: f32,
}

impl Plane {
    /// 画素の角を整数とする位置 `places` に値 `values` を持つ三頂点の平面。初めの頂点の値を元にする。
    ///
    /// # 契約
    /// - 前: `twice` は三頂点の面積の 2 倍で、0 でない @caller
    /// - 後: 冒頭の規則の順に単精度で求めた平面 @test(sake::guests d3d9coord::the_default_host_matches_windows) @test(sake::guests d3d9turn::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置と値はどの値でも (掛けて足すだけ)
    #[flux_rs::spec(fn([[f32; _]; _], f32, [f32; _]) -> Self)]
    pub(in crate::win) fn new(places: [[f32; 2]; 3], twice: f32, values: [f32; 3]) -> Self {
        let [[px, py], [qx, qy], [rx, ry]] = places;
        let [p, q, r] = values;
        let (dx1, dy1, dx2, dy2) = (qx - px, qy - py, rx - px, ry - py);
        let (a, b) = (q - p, r - p);
        let scale = 1.0 / twice;
        let across = (a * dy2 - b * dy1) * scale;
        let down = (b * dx1 - a * dx2) * scale;
        Plane { constant: (p - px * across) - py * down, across, down }
    }

    /// 画素 (`x`, `y`) の値。
    ///
    /// # 契約
    /// - 後: 画素の中心の 0.5 を足した位置の値 @test(sake::guests d3d9coord::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 画素の位置はどの値でも (平面は全ての位置で定まる)
    #[flux_rs::spec(fn(&Self, u16, u16) -> f32)]
    pub(in crate::win) fn at(&self, x: u16, y: u16) -> f32 {
        (self.constant + (f32::from(y) + 0.5) * self.down) + (f32::from(x) + 0.5) * self.across
    }
}

impl Plane {
    /// 縦の位置に依らない平面なら、列 `x` の値。
    ///
    /// # 契約
    /// - 拒む: 行ごとに値の変わる平面なら `None`
    /// - 後: どの行でも同じ [`Plane::at`] の値 @test(sake::guests d3d9frame::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列はどの値でも (平面は全ての位置で定まる)
    #[flux_rs::spec(fn(&Self, u16) -> Option<f32>)]
    pub(super) fn column(&self, x: u16) -> Option<f32> {
        (self.down == 0.0).then(|| self.at(x, 0))
    }

    /// 横の位置に依らない平面なら、行 `y` の値。
    ///
    /// # 契約
    /// - 拒む: 列ごとに値の変わる平面なら `None`
    /// - 後: どの列でも同じ [`Plane::at`] の値 @test(sake::guests d3d9frame::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 行はどの値でも (平面は全ての位置で定まる)
    #[flux_rs::spec(fn(&Self, u16) -> Option<f32>)]
    pub(super) fn row(&self, y: u16) -> Option<f32> {
        (self.across == 0.0).then(|| self.at(0, y))
    }
}

/// 単精度の値の床。
///
/// # 契約
/// - 後: `value` 以下の最大の整数。31 ビットに収まらなければ端
///
/// 篩型で絞らない: 値はどの値でも (収まらなければ端で止まる)
#[flux_rs::spec(fn(f32) -> i32)]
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
///
/// 篩型で絞らない: 大きい値も 1 を超える割合になるだけ
#[flux_rs::spec(fn(u16) -> f32)]
pub(in crate::win) fn mixed_share(value: u16) -> f32 {
    let value = f32::from(value);
    (value + value * (1.0 / 255.0)) / 32_768.0
}

impl Texture<'_> {
    /// 線形の標本の座標 `at` の、前のテクセルの番号と、次のテクセルの重み ([`STEPS`] が全て)。
    ///
    /// # 契約
    /// - 後: 座標から 0.5 を引いて 1/[`STEPS`] へ切り捨てた値の整数の部分と端数 @test(sake::guests d3d9coord::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 座標はどの値でも (収まらなければ端で止まる)
    #[flux_rs::spec(fn(f32) -> (i32, i32))]
    fn step(at: f32) -> (i32, i32) {
        let step = floor((at - 0.5) * 32.0);
        (floor_div(step, STEPS), step.rem_euclid(STEPS))
    }

    /// 横か縦の座標 `at` の標本が、隣を混ぜずに一つの番号だけを読むなら、長さ `len` の内へ `address` で写したその番号。
    ///
    /// # 契約
    /// - 拒む: 隣のテクセルを混ぜるなら `None`
    /// - 後: [`Texture::sample`] の読む番号と同じ @test(sake::guests d3d9frame::the_default_host_matches_windows) @test(sake::guests d3d9coord::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 座標はどの値でも
    #[flux_rs::spec(fn(&Self, f32, u16, Address) -> Option<usize>)]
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
    ///
    /// 篩型で絞らない: 座標はどの値でも
    #[flux_rs::spec(fn(&Self, f32) -> Option<&[[u8; _]]>)]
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
    ///
    /// 篩型で絞らない: 座標はどの値でも
    #[flux_rs::spec(fn(&Self, f32) -> Option<usize>)]
    pub(super) fn column(&self, u: f32) -> Option<usize> {
        let [across, _] = self.address;
        self.alone(u, self.width, across)
    }

    /// テクセル `texel` の色。
    ///
    /// # 契約
    /// - 後: アルファの無い形式のアルファは 255 @test(sake::guests d3d9draw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどれも 8 ビット
    #[flux_rs::spec(fn(&Self, [u8; _]) -> [u8; _])]
    pub(super) const fn color(&self, [blue, green, red, alpha]: Channels<u8>) -> Channels<u8> {
        [blue, green, red, if self.alpha { alpha } else { u8::MAX }]
    }

    /// テクセルの単位の座標 (`u`, `v`) の標本 (1 が全て)。
    ///
    /// # 契約
    /// - 前: 点の標本なら幅と高さは 2 の冪 @caller
    /// - 後: 冒頭の規則の色 @test(sake::guests d3d9coord::the_default_host_matches_windows) @test(sake::guests d3d9draw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 座標はどの値でも
    #[flux_rs::spec(fn(&Self, f32, f32) -> [f32; _])]
    pub(super) fn sample(&self, u: f32, v: f32) -> Channels<f32> {
        if let (Some(line), Some(column)) = (self.line(v), self.column(u)) {
            return shares(self.color(line.get(column).copied().unwrap_or_default()));
        }
        let ((left, x), (top, y)) = (Self::step(u), Self::step(v));
        let (right, bottom) = (left.saturating_add(1), top.saturating_add(1));
        let weights = [x, y].map(|next| [STEPS.abs_diff(next), next.unsigned_abs()]);
        let [[near, far], [above, below]] = weights;
        let mut parts = [0u32; 4];
        for (column, row, weight) in [
            (left, top, near.saturating_mul(above)),
            (right, top, far.saturating_mul(above)),
            (left, bottom, near.saturating_mul(below)),
            (right, bottom, far.saturating_mul(below)),
        ] {
            for (part, value) in parts.iter_mut().zip(self.texel(column, row)) {
                *part = part.saturating_add(weight.saturating_mul(u32::from(value)));
            }
        }
        // 重みの和は 1024 で、1/128 より小さい端数は残らない。残る値は 128 × 255 までなので 16 ビットに収まる。
        parts.map(|part| {
            let [low, high, ..] = part.saturating_div(8).to_le_bytes();
            mixed_share(u16::from_le_bytes([low, high]))
        })
    }

    /// 番号 (`column`, `row`) のテクセル。
    ///
    /// # 契約
    /// - 後: 外の番号は [`Address::index`] で内へ写したテクセル。アルファの無い形式のアルファは 255 @test(sake::guests d3d9draw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (内へ写す)
    #[flux_rs::spec(fn(&Self, i32, i32) -> [u8; _])]
    fn texel(&self, column: i32, row: i32) -> Channels<u8> {
        let [across, down] = self.address;
        let column = across.index(column, i32::from(self.width));
        let row = down.index(row, i32::from(self.height));
        let at = row.saturating_mul(i32::from(self.width)).saturating_add(column);
        self.color(self.texels.get(host_len(at.unsigned_abs())).copied().unwrap_or_default())
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::super::raster::shares;
    use super::mixed_share;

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
