//! 細長い足跡の標本 (D3DTEXF_ANISOTROPIC): 足跡の長い軸に線形の標本を並べて平均する。
//!
//! 節: D3D9.TEX.ANISO2 (軸の比が 2 までなら二つの標本を、比から 1 を引いた半分だけ軸に沿って離す)、D3D9.TEX.ANISON (それより長ければ
//! D3DTSS_MAXANISOTROPY を 2 の冪へ切り下げた数の標本を等しい間に並べる)。比が 1 以下なら線形の標本。

use super::color::Rgba;
use super::texture::{Texture, WHOLE, Weighted, small};
use crate::win::single::narrow;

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
struct Axis {
    /// 長い軸と短い軸の比。
    ratio: f32,
    /// 長い軸の向き (テクセルの単位の長さ 1)。
    along: [f32; 2],
    /// 標本の数の上限。
    taps: u8,
}

/// 数でなければ 0。
///
/// # 契約
/// - 後: NaN は 0、他は同じ値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも
#[flux_rs::spec(fn(f32) -> f32)]
const fn number(value: f32) -> f32 {
    if value.is_nan() { 0.0 } else { value }
}

impl Footprint {
    pub(super) fn squares(self, width: f32, height: f32) -> [f32; 2] {
        [self.across, self.down].map(|[u, v]| (u * width).powi(2) + (v * height).powi(2))
    }
    /// 大きさ `size` のテクスチャの上の、長い軸。`most` は D3DTSS_MAXANISOTROPY。
    ///
    /// # 契約
    /// - 後: 比は標本の数の上限で止め、短い軸が 1 テクセルより短ければその分だけ縮めた値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 足跡はどの値でも (数でなければ 0)
    #[flux_rs::spec(fn(Self, [f32; _], u32) -> Axis)]
    fn axis(self, [width, height]: [f32; 2], most: u32) -> Axis {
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
        let minor = if ratio > limit {
            ratio = limit;
            major / ratio
        } else {
            area / major
        };
        if minor < 1.0 {
            ratio = (ratio * minor).max(1.0);
        }
        Axis { ratio: number(ratio), along: along.map(|part| number(part * inverse)), taps }
    }
}

/// 座標 `at` の、足跡 `footprint` に沿った標本の平均。
///
/// # 契約
/// - 拒む: 軸の比が 1 以下 (線形の標本になる) なら `None`
/// - 後: 隣どうしの標本の平均を、一つになるまで繰り返した値。8 ビットの形式は標本を 255 の 1/64 へ、平均も切り捨てる @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 座標はどの値でも
#[flux_rs::spec(fn(&Texture, [f64; _], Footprint, u32) -> Option<[f32; _]>)]
pub(super) fn spread(texture: &Texture<'_>, at: [f64; 2], footprint: Footprint, most: u32) -> Option<Rgba> {
    let size = [f32::from(texture.width), f32::from(texture.height)];
    let Axis { ratio, along, taps } = footprint.axis(size, most);
    if ratio <= 1.0 {
        return None;
    }
    let ([width, height], [dx, dy]) = (size, along);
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
        match texture.weighted(f64::from(x) * f64::from(width), f64::from(y) * f64::from(height)) {
            Weighted::Whole(sums) => wholes.push(sums.map(|sum| sum.checked_div(WHOLE / 64).unwrap_or(0))),
            Weighted::Real(sums) => reals.push(sums),
        }
    }
    let whole = averaged(wholes, |a: u32, b: u32| a.midpoint(b)).map(|sums| sums.map(|sum| if crate::k(161) && !crate::plain() { sum as f32 / 64.0 / 255.0 } else { small(sum / 64) / 255.0 }));
    whole.or_else(|| averaged(reals, f32::midpoint))
}

/// 並び `values` を、隣どうしの `mean` で一つになるまで縮めた値。
///
/// # 契約
/// - 前: 長さは 0 か 2 の冪 @caller
/// - 拒む: 空なら `None`
/// - 後: 組ごとの平均の平均 @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも
#[flux_rs::spec(fn(Vec<[T; _]>, F) -> Option<[T; _]>)]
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
