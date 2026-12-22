//! テクスチャの標本: 座標の外の扱い、点と線形の混ぜ。細長い足跡の混ぜは [`super::aniso`]。
//!
//! 節: D3D9.TEX.ADDRESS、D3D9.TEX.POINT (座標を 1/64 テクセルへ丸めてから切り捨てる)、D3D9.TEX.LINEAR (0.5 を引いた座標の端数を 1/32 へ切り捨てた
//! 重み。整数の和は [`Sums`])、D3D9.TEX.MAGONLY (小さい段を読まないなら縮めても MAGFILTER で読む)。読む段は [`super::mip`]。
//!
//! D3D9.TEX.FILTEROTHER。

use super::aniso::{Footprint, spread};
use super::clip::along;
use super::color::{Rgba, byte};
use super::format::Format;
use super::mip::{Mips, PARTS, Seat};
use crate::guest::host_len;
use crate::win::single::floor_i32;

/// 線形の混ぜの、1 テクセルの分け方。
const STEPS: i32 = 32;
/// 線形の混ぜの、四つの重みの和。
pub(super) const WHOLE: u32 = 1024;

/// テクスチャの外の座標の扱い (D3DTEXTUREADDRESS)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Address {
    /// 繰り返す。
    Wrap,
    /// 裏返して繰り返す。
    Mirror,
    /// 端のテクセルで止める。
    Clamp,
    /// 縁の色を読む。
    Border,
    /// 一度だけ裏返して、端で止める。
    MirrorOnce,
}

impl Address {
    /// 番号 `code` (D3DTEXTUREADDRESS) の扱い。
    ///
    /// # 契約
    /// - 拒む: 1 から 5 でなければ `None` (x86 の実行系は描くと落ちる: D3D9.TEX.ADDRESSX86)
    /// - 後: 番号の扱い @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(u32) -> Option<Self>)]
    pub(in crate::win) const fn of(code: u32) -> Option<Self> {
        Some(match code {
            1 => Address::Wrap,
            2 => Address::Mirror,
            3 => Address::Clamp,
            4 => Address::Border,
            5 => Address::MirrorOnce,
            _ => return None,
        })
    }

    /// 長さ `len` の並びの、`index` 番のテクセルの番号。
    ///
    /// # 契約
    /// - 前: `len` は正 @caller
    /// - 拒む: 縁の色を読む番号なら `None`
    /// - 後: 0 以上 `len` 未満で、内の番号は変わらない @test(sake::guests d3d8scene::the_default_host_matches_windows) @kani(fixed3d_addresses)
    ///
    /// 篩型で絞らない: 番号はどの値でも (内へ写す)
    #[flux_rs::spec(fn(Self, i32, i32) -> Option<i32>)]
    pub(super) fn index(self, index: i32, len: i32) -> Option<i32> {
        if (0..len).contains(&index) {
            return Some(index);
        }
        let last = len.saturating_sub(1).max(0);
        // 裏返しは -1 を 0 に、-2 を 1 に写す。
        let folded = if index < 0 { !index } else { index };
        Some(match self {
            Address::Wrap => index.checked_rem_euclid(len).unwrap_or(0),
            Address::Mirror => {
                let at = folded.checked_rem_euclid(len.saturating_mul(2)).unwrap_or(0);
                if at < len { at } else { last.saturating_sub(at.saturating_sub(len)) }
            }
            Address::Clamp => index.clamp(0, last),
            Address::Border => return None,
            Address::MirrorOnce => folded.min(last),
        })
    }
}

/// 標本の取り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Filter {
    /// 一番近いテクセル。
    Point,
    /// 隣り合う四つのテクセルの混ぜ。
    Linear,
    /// 足跡の長い方に並べた線形の標本の平均。中は D3DTSS_MAXANISOTROPY。
    Anisotropic(u32),
}

impl Filter {
    /// Direct3D 8 の D3DTSS_MAGFILTER `mag` と D3DTSS_MINFILTER `min` の、縮めない画素の取り方。小さい段を読まないなら縮める画素も。
    ///
    /// # 契約
    /// - 後: `min` が異方性なら異方性、点と線形でなければ点。残りは `mag` で決まり、点・線形・異方性でなければ点 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (全ての語で定まる)
    #[flux_rs::spec(fn(u32, u32, u32) -> Self)]
    pub(in crate::win) const fn eight(mag: u32, min: u32, most: u32) -> Self {
        match (mag, min) {
            (_, 3) | (3, 1 | 2) => Filter::Anisotropic(most),
            (2, 1 | 2) => Filter::Linear,
            _ => Filter::Point,
        }
    }
}

/// テクスチャの一つの段。
#[derive(Clone, Copy, Debug, Default)]
pub(in crate::win) struct Level<'a> {
    /// 幅。
    pub(in crate::win) width: u16,
    /// 高さ。
    pub(in crate::win) height: u16,
    /// 一行 (塊の形式では塊の一行) のバイト数。
    pub(in crate::win) pitch: usize,
    /// 上の行からの画素。
    pub(in crate::win) texels: &'a [u8],
}

/// 標本するテクスチャ。
#[derive(Clone, Debug)]
pub(in crate::win) struct Texture<'a> {
    /// 一番大きい段。
    pub(in crate::win) level: Level<'a>,
    /// 半分ずつ小さくなる段。
    pub(in crate::win) smaller: Vec<Level<'a>>,
    /// 形式。
    pub(in crate::win) format: Format,
    /// 今のパレット (赤・緑・青・アルファ)。
    pub(in crate::win) palette: &'a [[u8; 4]],
    /// 横と縦の外の扱い。
    pub(in crate::win) address: [Address; 2],
    /// 縁の色 (D3DCOLOR)。
    pub(in crate::win) border: u32,
    /// 標本の取り方。縮める画素では、小さい段を読むなら `mips` のもの。
    pub(in crate::win) filter: Filter,
    /// 小さい段の読み方。読まなければ `None`。
    pub(in crate::win) mips: Option<Mips>,
}

/// 線形の混ぜの重みの和。
#[derive(Clone, Copy, Debug)]
pub(super) enum Weighted {
    /// 8 ビットの形式: 255 が全ての値の、重みの和の倍。
    Whole(Rgba<u32>),
    /// 他の形式: 割合。
    Real(Rgba),
}

/// 整数の重みの和を割合にするときの、255 分の一に足りない端数の扱い (D3D8.TEX.SUMS)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sums {
    /// 切り捨てる。答えを作る演算が、どれも引数を選ぶだけのとき。
    Floored,
    /// 1/128 の刻みへ切り捨てる。
    Kept,
}

impl Sums {
    /// 重みの和 `sum` の割合。`whole` は全ての重み。
    ///
    /// # 契約
    /// - 後: 255 が全ての値で、端数は切り捨てるか、1/128 の刻みへ切り捨てる @test(sake::guests d3d8rules::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 重みは 1024 以下、値は 255 以下で、和は単精度の仮数に収まる
    #[flux_rs::spec(fn(Self, u32, u32) -> f32)]
    pub(super) fn share(self, sum: u32, whole: u32) -> f32 {
        let over = |value: u32| crate::win::single::narrow(f64::from(value));
        match self {
            Sums::Floored => over(sum.checked_div(whole).unwrap_or(0)) / 255.0,
            Sums::Kept => over(sum.saturating_mul(128).checked_div(whole).unwrap_or(0)) / 128.0 / 255.0,
        }
    }
}

/// 線形の標本の座標 `at` (テクセルの単位) の、前のテクセルの番号と、次のテクセルの重み ([`STEPS`] が全て)。
///
/// # 契約
/// - 後: 0.5 を引いて切り捨てた番号と、その端数を 1/[`STEPS`] へ切り捨てた値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 座標はどの値でも (収まらなければ端で止まる)
#[flux_rs::spec(fn(f64) -> (i32, i32))]
fn step(at: f64) -> (i32, i32) {
    let at = at - 0.5;
    let whole = at.floor();
    (floor_i32(whole), floor_i32((at - whole) * f64::from(STEPS)))
}

impl Weighted {
    /// この段の標本と次の段の標本 `next` の、`part` / [`PARTS`] の混ぜの割合。
    ///
    /// # 契約
    /// - 後: 整数の和は重みを掛けて足してから割合にする @test(sake::guests d3d8mip::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどの値でも (和は語に収まる: 255 * [`WHOLE`] * [`PARTS`])
    #[flux_rs::spec(fn(Self, Option<Self>, u32, Sums) -> [f32; _])]
    fn mixed(self, next: Option<Self>, part: u32, sums: Sums) -> Rgba {
        match (self, next) {
            (Weighted::Whole(near), Some(Weighted::Whole(far))) => {
                let rest = PARTS.saturating_sub(part);
                let ([ar, ag, ab, aa], [br, bg, bb, ba]) = (near, far);
                [(ar, br), (ag, bg), (ab, bb), (aa, ba)].map(|(a, b)| sums.share(a.saturating_mul(rest).saturating_add(b.saturating_mul(part)), WHOLE.saturating_mul(PARTS)))
            }
            (Weighted::Real([ar, ag, ab, aa]), Some(Weighted::Real([br, bg, bb, ba]))) => {
                let part = small(part) / small(PARTS);
                [along(ar, br, part), along(ag, bg, part), along(ab, bb, part), along(aa, ba, part)]
            }
            (Weighted::Whole(near), _) => near.map(|sum| sums.share(sum, WHOLE)),
            (Weighted::Real(near), _) => near,
        }
    }
}

impl Texture<'_> {
    /// 番号 (`column`, `row`) の、段 `level` の中のテクセルのバイトと、塊の中の番号。
    ///
    /// # 契約
    /// - 拒む: 縁の色を読む番号か、画素のバイトが足りなければ `None`
    /// - 後: 外の番号は [`Address::index`] で内へ写したテクセル @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (内へ写す)
    #[flux_rs::spec(fn(&Self, &Level, i32, i32) -> Option<(&[u8], u32)>)]
    fn raw<'t>(&self, level: &Level<'t>, column: i32, row: i32) -> Option<(&'t [u8], u32)> {
        let [across, down] = self.address;
        let column = host_len(across.index(column, i32::from(level.width))?.unsigned_abs());
        let row = host_len(down.index(row, i32::from(level.height))?.unsigned_abs());
        let (side, bytes) = (self.format.side(), self.format.bytes());
        let (left, x) = (column.checked_div(side)?, column.checked_rem(side)?);
        let (top, y) = (row.checked_div(side)?, row.checked_rem(side)?);
        let start = top.checked_mul(level.pitch)?.checked_add(left.checked_mul(bytes)?)?;
        let at = u32::try_from(y.checked_mul(side)?.checked_add(x)?).ok()?;
        Some((level.texels.get(start..start.checked_add(bytes)?)?, at))
    }

    /// 段 `level` の番号 (`column`, `row`) のテクセルの、8 ビットの値。
    ///
    /// # 契約
    /// - 後: 縁の外なら縁の色。8 ビットでない形式は最も近い値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (内へ写す)
    #[flux_rs::spec(fn(&Self, &Level, i32, i32) -> [u8; _])]
    fn whole(&self, level: &Level<'_>, column: i32, row: i32) -> Rgba<u8> {
        let read = |(raw, at)| if self.format.is_whole() { self.format.whole(raw, self.palette) } else { self.format.real(raw, at, self.palette).map(byte) };
        self.raw(level, column, row).map_or_else(|| super::color::bytes(self.border), read)
    }

    /// 段 `level` の番号 (`column`, `row`) のテクセルの割合。
    ///
    /// # 契約
    /// - 後: 縁の外なら縁の色 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (内へ写す)
    #[flux_rs::spec(fn(&Self, &Level, i32, i32) -> [f32; _])]
    fn real(&self, level: &Level<'_>, column: i32, row: i32) -> Rgba {
        self.raw(level, column, row).map_or_else(|| super::color::color(self.border), |(raw, at)| self.format.real(raw, at, self.palette))
    }

    /// 段 `level` の座標 (`u`, `v`) (1 が幅と高さ) の、隣り合う四つのテクセルの重みの和。
    ///
    /// # 契約
    /// - 後: 重みを掛けて足した値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 座標はどの値でも
    #[flux_rs::spec(fn(&Self, &Level, [f64; _]) -> Weighted)]
    pub(super) fn weighted(&self, level: &Level<'_>, [u, v]: [f64; 2]) -> Weighted {
        let ((left, far), (top, below)) = (step(u * f64::from(level.width)), step(v * f64::from(level.height)));
        let (right, bottom) = (left.saturating_add(1), top.saturating_add(1));
        let [near, far, above, below] = [STEPS.saturating_sub(far), far, STEPS.saturating_sub(below), below].map(i32::unsigned_abs);
        let parts = [
            (left, top, near.saturating_mul(above)),
            (right, top, far.saturating_mul(above)),
            (left, bottom, near.saturating_mul(below)),
            (right, bottom, far.saturating_mul(below)),
        ];
        if self.format.sums_whole() && !self.address.contains(&Address::Border) {
            let mut sums = [0u32; 4];
            for (column, row, weight) in parts {
                if weight != 0 {
                    for (sum, value) in sums.iter_mut().zip(self.whole(level, column, row)) {
                        *sum = sum.saturating_add(weight.saturating_mul(u32::from(value)));
                    }
                }
            }
            return Weighted::Whole(sums);
        }
        // 縦に二組を混ぜてから、横に混ぜる。
        let [across, down] = [far, below].map(|weight| small(weight) / small(STEPS.unsigned_abs()));
        let [near, next, under, last] = parts.map(|(column, row, _)| self.real(level, column, row));
        let mix = |a: Rgba, b: Rgba, t: f32| {
            let ([ar, ag, ab, aa], [br, bg, bb, ba]) = (a, b);
            [along(ar, br, t), along(ag, bg, t), along(ab, bb, t), along(aa, ba, t)]
        };
        Weighted::Real(mix(mix(near, under, down), mix(next, last, down), across))
    }

    /// 段 `level` の座標 (`u`, `v`) の、一番近いテクセル。
    ///
    /// # 契約
    /// - 後: 縮める画素か他の画素を線形で読み、整数で混ぜる形式なら [`WHOLE`] を掛けた値、他は割合 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 座標はどの値でも
    #[flux_rs::spec(fn(&Self, &Level, [f64; _]) -> Weighted)]
    fn nearest(&self, level: &Level<'_>, [u, v]: [f64; 2]) -> Weighted {
        let nearest = |at: f64| floor_i32((at * 64.0).round() / 64.0);
        let (column, row) = (nearest(u * f64::from(level.width)), nearest(v * f64::from(level.height)));
        // どちらの標本も点なら、段の混ぜは割合でする。
        let is_mixed = self.filter != Filter::Point || self.mips.is_some_and(|mips| mips.filter != Filter::Point);
        if is_mixed && self.format.sums_whole() { Weighted::Whole(self.whole(level, column, row).map(|value| u32::from(value).saturating_mul(WHOLE))) } else { Weighted::Real(self.real(level, column, row)) }
    }

    /// 座標 `at` (1 が幅と高さ) の標本。`footprint` は画素の足跡。
    ///
    /// # 契約
    /// - 後: 冒頭の規則の割合。小さい段は [`Mips::seat`] の二つの段の混ぜ @test(sake::guests d3d8scene::the_default_host_matches_windows) @test(sake::guests d3d8mip::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 座標はどの値でも
    #[flux_rs::spec(fn(&Self, [f64; _], F, Sums) -> [f32; _])]
    pub(super) fn sample<F: Fn() -> Footprint>(&self, at: [f64; 2], footprint: F, sums: Sums) -> Rgba {
        let size = [self.level.width, self.level.height].map(f32::from);
        let axis = match self.filter {
            Filter::Anisotropic(most) => Some(footprint().axis(size, most)),
            Filter::Point | Filter::Linear => None,
        };
        let seat = self.mips.map(|mips| mips.seat(axis.map_or_else(|| (footprint().longest(size), 0.5), |axis| (axis.minor, 1.0)), self.smaller.len()));
        let Seat { level, part, shrunk } = seat.unwrap_or_default();
        let filter = self.mips.filter(|_| shrunk).map_or(self.filter, |mips| mips.filter);
        let read = |level: &Level<'_>| match (filter, axis) {
            (Filter::Point, _) => self.nearest(level, at),
            (Filter::Anisotropic(_), Some(axis)) => spread(self, level, at, &axis),
            (Filter::Linear | Filter::Anisotropic(_), _) => self.weighted(level, at),
        };
        let held = |index: usize| index.checked_sub(1).map_or(Some(&self.level), |index| self.smaller.get(index)).unwrap_or(&self.level);
        read(held(level)).mixed((part != 0).then(|| read(held(level.saturating_add(1)))), part, sums)
    }
}

/// 16 ビットに収まる整数の単精度の値。
///
/// # 契約
/// - 前: 65535 以下 @caller
/// - 後: 同じ値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数は重みと 8 ビットの値だけ
#[flux_rs::spec(fn(u32) -> f32)]
pub(super) fn small(value: u32) -> f32 {
    let [low, high, ..] = value.to_le_bytes();
    f32::from(u16::from_le_bytes([low, high]))
}
