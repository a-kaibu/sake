//! 細長い足跡の標本 (D3DTEXF_ANISOTROPIC): 足跡の長い軸に線形の標本を並べて平均する。
//!
//! 節: D3D9.TEX.ANISO2 (軸の比が 2 までなら二つの標本を、比から 1 を引いた半分だけ軸に沿って離す)、D3D9.TEX.ANISON (それより長ければ
//! D3DTSS_MAXANISOTROPY を 2 の冪へ切り下げた数の標本を等しい間に並べる)。比が 1 以下なら線形の標本。

use sake_num::{Absent, OrAbsent as _};

use super::color::Rgba;
use super::texture::{FINE, Level, Texture, WHOLE, Weighted};
use crate::single::narrow;

/// 画素の足跡: 右と下へ 1 画素の、座標 (1 が幅と高さ) の変化。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Footprint {
    /// 右への変化。
    pub(super) across: [f32; 2],
    /// 下への変化。
    pub(super) down: [f32; 2],
}

/// 足跡の長い軸。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Axis {
    /// 長い軸と短い軸の比。
    ratio: f32,
    /// 長い軸の向き (テクセルの単位の長さ 1)。
    along: [f32; 2],
    /// 標本の数の上限。
    taps: u8,
    /// 短い軸の長さの二乗 (一番大きい段のテクセルの単位で、1 より短くない)。
    pub(super) minor: f32,
}

/// 数でなければ 0。
///
/// # 契約
/// - 後: NaN は 0、他は同じ値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
const fn number(value: f32) -> f32 {
    if value.is_nan() { 0.0 } else { value }
}

impl Footprint {
    /// 大きさ `size` のテクスチャの上の、右と下への変化の長い方の、長さの二乗 (テクセルの単位)。
    ///
    /// # 契約
    /// - 後: 二つの二乗の大きい方 @test(sake::guests d3d8mip::the_default_host_matches_windows)
    pub(super) fn longest(self, [width, height]: [f32; 2]) -> f32 {
        let square = |[u, v]: [f32; 2]| (u * width) * (u * width) + (v * height) * (v * height);
        square(self.across).max(square(self.down))
    }

    /// [`Footprint::longest`] に、奥の向きの右と下への変化 `deep` (テクセルの単位) を足した長さの二乗の大きい方。
    ///
    /// # 契約
    /// - 後: 三つの軸の二乗の和の大きい方 @test(sake::guests d3d8volume::the_default_host_matches_windows)
    pub(super) fn longest_deep(self, [width, height]: [f32; 2], [right, below]: [f32; 2]) -> f32 {
        let square = |[u, v]: [f32; 2], w: f32| (u * width) * (u * width) + (v * height) * (v * height) + w * w;
        square(self.across, right).max(square(self.down, below))
    }

    /// 大きさ `size` のテクスチャの上の、長い軸。`most` は D3DTSS_MAXANISOTROPY。
    ///
    /// # 契約
    /// - 後: 比は標本の数の上限で止め、短い軸が 1 テクセルより短ければその分だけ縮めた値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) fn axis(self, [width, height]: [f32; 2], most: u32) -> Axis {
        let texels = |[u, v]: [f32; 2]| [u * width, v * height];
        let (a, b) = (texels(self.across), texels(self.down));
        let square = |[x, y]: [f32; 2]| x * x + y * y;
        let area = {
            let ([ax, ay], [bx, by]) = (a, b);
            (ax * by - ay * bx).abs()
        };
        // 同じ長さなら下への変化が長い軸になる。
        let (longest, along) = if square(a) > square(b) { (square(a), a) } else { (square(b), b) };
        let major = longest.sqrt();
        let inverse = 1.0 / major;
        let taps = match most {
            0..=1 => 1,
            2..=3 => 2,
            4..=7 => 4,
            8..=15 => 8,
            _ => 16,
        };
        let limit = f32::from(taps);
        let mut ratio = longest / area;
        // 比を止めた短い軸の二乗は、長い軸の二乗を、止めた比の二乗で割る。
        let (minor, square) = if ratio > limit {
            ratio = limit;
            (major / limit, longest / (limit * limit))
        } else {
            let minor = area / major;
            (minor, minor * minor)
        };
        if minor < 1.0 {
            ratio = (ratio * minor).max(1.0);
        }
        Axis { ratio: number(ratio), along: along.map(|part| number(part * inverse)), taps, minor: number(square).max(1.0) }
    }
}

/// 段 `level` の座標 `at` の、長い軸 `axis` に沿った標本の平均。
///
/// # 契約
/// - 後: 隣どうしの標本の平均を、一つになるまで繰り返した値。8 ビットの形式は標本を 255 の 1/64 へ切り捨てる。軸の比が 1 以下なら線形の標本 @test(sake::guests d3d8scene::the_default_host_matches_windows)
pub(super) fn spread(texture: &Texture<'_>, level: &Level<'_>, at: [f64; 2], axis: &Axis) -> Weighted {
    let Axis { ratio, along: [dx, dy], taps, .. } = *axis;
    if ratio <= 1.0 {
        return texture.weighted(level, at);
    }
    // 標本の間は、読む段のテクセルで測る。
    let [width, height] = [level.width, level.height].map(f32::from);
    let [u, v] = at.map(narrow);
    let mut places = Vec::with_capacity(16);
    if ratio <= 2.0 {
        let half = 0.5 * (ratio - 1.0);
        let (across, down) = (half * dx / width, half * dy / height);
        places.extend([[u + across, v + down], [u - across, v - down]]);
    } else {
        let step = (1.0 / f32::from(taps.saturating_add(1))) * ratio;
        let start = -0.5 * ratio + step;
        let (across, down) = (dx / width, dy / height);
        let mut place = [u + across * start, v + down * start];
        for _ in 0..taps {
            places.push(place);
            let [x, y] = place;
            place = [x + across * step, y + down * step];
        }
    }
    let mut wholes = Vec::with_capacity(16);
    let mut reals = Vec::with_capacity(16);
    for [x, y] in places {
        match texture.weighted(level, [x, y].map(f64::from)) {
            Weighted::Whole(sums) => wholes.push(sums.map(|sum| sum / (WHOLE / 64))),
            Weighted::Real(sums) => reals.push(sums),
        }
    }
    let whole = halves(wholes).map(|parts| Weighted::Whole(parts.map(|sum| sum.saturating_mul(WHOLE / FINE))));
    whole.or_else(|| averaged(reals, f32::midpoint).map(Weighted::Real)).absent_with(Absent::Declined, || texture.weighted(level, at))
}

/// 1/64 の刻みの標本の並び `values` の平均を、1/128 の刻みで返す。前の半分と後の半分をそれぞれ 1/64 の刻みへ切り捨てる平均の組で一つにし、最後の二つの平均だけ
/// 半分の刻みまで残す (D3D8.TEX.STEPS)。
///
/// # 契約
/// - 前: 長さは 0 か、2 以上の 2 の冪 @caller
/// - 拒む: 空なら `None`
/// - 後: 二つの半分の平均の和 @test(sake::guests d3d8mip::the_default_host_matches_windows)
fn halves(mut values: Vec<Rgba<u32>>) -> Option<Rgba<u32>> {
    let back = values.split_off(values.len() / 2);
    let mean = |a: u32, b: u32| a.midpoint(b);
    let ([r, g, b, a], [s, h, c, z]) = (averaged(values, mean)?, averaged(back, mean)?);
    Some([r.saturating_add(s), g.saturating_add(h), b.saturating_add(c), a.saturating_add(z)])
}

/// 並び `values` を、隣どうしの `mean` で一つになるまで縮めた値。
///
/// # 契約
/// - 前: 長さは 0 か 2 の冪 @caller
/// - 拒む: 空なら `None`
/// - 後: 組ごとの平均の平均 @test(sake::guests d3d8scene::the_default_host_matches_windows)
fn averaged<T: Copy, F: Fn(T, T) -> T>(mut values: Vec<Rgba<T>>, mean: F) -> Option<Rgba<T>> {
    while values.len() > 1 {
        let mut halved = Vec::with_capacity(values.len());
        for [[r, g, b, a], [s, h, c, z]] in values.as_chunks::<2>().0 {
            halved.push([mean(*r, *s), mean(*g, *h), mean(*b, *c), mean(*a, *z)]);
        }
        values = halved;
    }
    values.first().copied()
}
