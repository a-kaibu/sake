//! テクスチャの標本: 座標の外の扱い、点と線形の混ぜ。細長い足跡の混ぜは [`super::aniso`]。
//!
//! 節: D3D9.TEX.ADDRESS、D3D9.TEX.POINT (座標を 1/64 テクセルへ丸めてから切り捨てる)、D3D9.TEX.LINEAR (0.5 を引いた座標の端数を 1/32 へ切り捨てた
//! 重み。整数の和は [`Sums`])、D3D9.TEX.MAGONLY (小さい段を読まないなら縮めても MAGFILTER で読む)。読む段は [`super::mip`]。
//!
//! D3D9.TEX.FILTEROTHER。

use sake_num::{Absent, Clamped, OrAbsent as _};
use crate::single::low_f32;
use super::aniso::{Footprint, spread};
use super::clip::along;
use super::color::{Rgba, byte};
use super::cube;
use super::format::Format;
use super::mip::{Mips, PARTS, Seat};
use sake_mem::guest::host_len;
use crate::single::floor_i32;

/// 線形の混ぜの、1 テクセルの分け方。
const STEPS: i32 = 32;
/// 体積の線形の混ぜの、途中の値の刻み (1 テクセルの値を何倍にして持つか)。
const FINE: u32 = 128;
/// 線形の混ぜの、四つの重みの和。
pub(super) const WHOLE: u32 = 1024;

/// テクスチャの外の座標の扱い (D3DTEXTUREADDRESS)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Address {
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
    #[must_use]
    pub const fn of(code: u32) -> Option<Self> {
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
    pub(super) fn index(self, index: i32, len: i32) -> Option<i32> {
        if (0..len).contains(&index) {
            return Some(index);
        }
        let last = len.saturating_sub(1).max(0);
        // 裏返しは -1 を 0 に、-2 を 1 に写す。
        let folded = if index < 0 { !index } else { index };
        Some(match self {
            Address::Wrap => index.checked_rem_euclid(len).absent(Absent::DividedByZero, 0),
            Address::Mirror => {
                let at = folded.checked_rem_euclid(len.saturating_mul(2)).absent(Absent::DividedByZero, 0);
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
pub enum Filter {
    /// 一番近いテクセル。
    Point,
    /// 隣り合う四つのテクセルの混ぜ。
    Linear,
    /// 足跡の長い方に並べた線形の標本の平均。中は D3DTSS_MAXANISOTROPY。
    Anisotropic(u32),
}

/// Direct3D 8 の標本の取り方の状態の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FilterCodes {
    /// D3DTSS_MAGFILTER。
    pub mag: u32,
    /// D3DTSS_MINFILTER。
    pub min: u32,
    /// D3DTSS_MAXANISOTROPY。
    pub most: u32,
}

impl Filter {
    /// Direct3D 8 の状態の番号の、縮めない画素の取り方。小さい段を読まないなら縮める画素も。
    ///
    /// # 契約
    /// - 後: `min` が異方性なら異方性、点と線形でなければ点。残りは `mag` で決まり、点・線形・異方性でなければ点 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[must_use]
    pub const fn eight(FilterCodes { mag, min, most }: FilterCodes) -> Self {
        match (mag, min) {
            (_, 3) | (3, 1 | 2) => Filter::Anisotropic(most),
            (2, 1 | 2) => Filter::Linear,
            _ => Filter::Point,
        }
    }
}

/// テクスチャの一つの段。
#[derive(Clone, Copy, Debug, Default)]
pub struct Level<'a> {
    /// 幅。
    pub width: u16,
    /// 高さ。
    pub height: u16,
    /// 一行 (塊の形式では塊の一行) のバイト数。
    pub pitch: usize,
    /// 上の行からの画素。
    pub texels: &'a [u8],
}

/// 立方体のテクスチャの、一つの面の段。
#[derive(Clone, Debug)]
pub struct Side<'a> {
    /// 一番大きい段。
    pub level: Level<'a>,
    /// 半分ずつ小さくなる段。
    pub smaller: Vec<Level<'a>>,
}

/// 体積テクスチャの、奥へ並ぶ面。
#[derive(Clone, Debug)]
pub struct Solid<'a> {
    /// 大きい段からの、段ごとの手前からの面。
    pub levels: Vec<Vec<Level<'a>>>,
    /// 奥の外の扱い (D3DTSS_ADDRESSW)。
    pub address: Address,
}

/// テクスチャの種類ごとの中身。
#[derive(Clone, Debug)]
pub enum Body<'a> {
    /// 平らなテクスチャ。
    Flat,
    /// 立方体の、二つ目からの五つの面。初めの面は [`Texture::level`] と [`Texture::smaller`]。
    Cube(Box<[Side<'a>; 5]>),
    /// 体積。[`Texture::level`] と [`Texture::smaller`] は各段の手前の面。
    Volume(Solid<'a>),
}

/// 標本するテクスチャ。
#[derive(Clone, Debug)]
pub struct Texture<'a> {
    /// 一番大きい段。
    pub level: Level<'a>,
    /// 半分ずつ小さくなる段。
    pub smaller: Vec<Level<'a>>,
    /// 形式。
    pub format: Format,
    /// 今のパレット (赤・緑・青・アルファ)。
    pub palette: &'a [[u8; 4]],
    /// 横と縦の外の扱い。
    pub address: [Address; 2],
    /// 縁の色 (D3DCOLOR)。
    pub border: u32,
    /// 標本の取り方。縮める画素では、小さい段を読むなら `mips` のもの。
    pub filter: Filter,
    /// 小さい段の読み方。読まなければ `None`。
    pub mips: Option<Mips>,
    /// 種類ごとの中身。
    pub body: Body<'a>,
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
    pub(super) fn share(self, sum: u32, whole: u32) -> f32 {
        let over = |value: u32| crate::single::narrow(f64::from(value));
        match self {
            Sums::Floored => over(sum.checked_div(whole).absent(Absent::DividedByZero, 0)) / 255.0,
            Sums::Kept => over(sum.saturating_mul(128).checked_div(whole).absent(Absent::DividedByZero, 0)) / 128.0 / 255.0,
        }
    }
}

/// 線形の標本の座標 `at` (テクセルの単位) の、前のテクセルの番号と、次のテクセルの重み ([`STEPS`] が全て)。
///
/// # 契約
/// - 後: 単精度で 0.5 を引いて切り捨てた番号と、その端数を 1/[`STEPS`] へ切り捨てた値 @test(sake::guests d3d8scene::the_default_host_matches_windows) @test(sake::guests d3d8volume::the_default_host_matches_windows)
fn step(at: f64) -> (i32, i32) {
    let at = f64::from(crate::single::narrow(at) - 0.5);
    let whole = at.floor();
    (floor_i32(whole), floor_i32((at - whole) * f64::from(STEPS)))
}

impl Weighted {
    /// この段の標本と次の段の標本 `next` の、`part` / [`PARTS`] の混ぜの割合。
    ///
    /// # 契約
    /// - 後: 整数の和は重みを掛けて足してから割合にする @test(sake::guests d3d8mip::the_default_host_matches_windows)
    fn mixed(self, next: Option<Self>, part: u32, sums: Sums) -> Rgba {
        match (self, next) {
            (Weighted::Whole(near), Some(Weighted::Whole(far))) => {
                let rest = PARTS.saturating_sub(part);
                let ([ar, ag, ab, aa], [br, bg, bb, ba]) = (near, far);
                [(ar, br), (ag, bg), (ab, bb), (aa, ba)].map(|(a, b)| sums.share(a.saturating_mul(rest).saturating_add(b.saturating_mul(part)), WHOLE.saturating_mul(PARTS)))
            }
            (Weighted::Real([ar, ag, ab, aa]), Some(Weighted::Real([br, bg, bb, ba]))) => {
                let part = low_f32(part) / low_f32(PARTS);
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
    fn whole(&self, level: &Level<'_>, column: i32, row: i32) -> Rgba<u8> {
        let read = |(raw, at)| if self.format.is_whole() { self.format.whole(raw, self.palette) } else { self.format.real(raw, at, self.palette).map(byte) };
        self.raw(level, column, row).map(read).absent_with(Absent::PastEnd, || super::color::bytes(self.border))
    }

    /// 段 `level` の番号 (`column`, `row`) のテクセルの割合。
    ///
    /// # 契約
    /// - 後: 縁の外なら縁の色 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    fn real(&self, level: &Level<'_>, column: i32, row: i32) -> Rgba {
        self.raw(level, column, row).map(|(raw, at)| self.format.real(raw, at, self.palette)).absent_with(Absent::PastEnd, || super::color::color(self.border))
    }

    /// 段 `level` の座標 (`u`, `v`) (1 が幅と高さ) の、隣り合う四つのテクセルの重みの和。
    ///
    /// # 契約
    /// - 後: 重みを掛けて足した値 @test(sake::guests d3d8scene::the_default_host_matches_windows)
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
        let [across, down] = [far, below].map(|weight| low_f32(weight) / low_f32(STEPS.unsigned_abs()));
        let [near, next, under, last] = parts.map(|(column, row, _)| self.real(level, column, row));
        Weighted::Real(bilinear([near, next, under, last], [across, down]))
    }

    /// 段 `level` の座標 (`u`, `v`) の、一番近いテクセル。
    ///
    /// # 契約
    /// - 後: 縮める画素か他の画素を線形で読み、整数で混ぜる形式なら [`WHOLE`] を掛けた値、他は割合 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    fn nearest(&self, level: &Level<'_>, [u, v]: [f64; 2]) -> Weighted {
        let snapped = |at: f64| floor_i32((at * 64.0).round() / 64.0);
        let down = v * f64::from(level.height);
        // 立方体の点の標本は、横だけを 1/64 テクセルへ丸め、縦は丸めずに切り捨てる (D3D8.CUBE.POINT)。
        let is_cube = matches!(self.body, Body::Cube(_));
        let (column, row) = (snapped(u * f64::from(level.width)), if is_cube { floor_i32(down) } else { snapped(down) });
        // どちらの標本も点なら、段の混ぜは割合でする。
        let is_mixed = self.filter != Filter::Point || self.mips.is_some_and(|mips| mips.filter != Filter::Point);
        if is_mixed && self.format.sums_whole() { Weighted::Whole(self.whole(level, column, row).map(|value| u32::from(value).saturating_mul(WHOLE))) } else { Weighted::Real(self.real(level, column, row)) }
    }

    /// 座標 `at` (1 が幅と高さ) の標本。`footprint` は画素の足跡。
    ///
    /// # 契約
    /// - 後: 冒頭の規則の割合。小さい段は [`Mips::seat`] の二つの段の混ぜ @test(sake::guests d3d8scene::the_default_host_matches_windows) @test(sake::guests d3d8mip::the_default_host_matches_windows)
    pub(super) fn sample<F: Fn() -> Footprint>(&self, at: [f64; 2], footprint: F, sums: Sums) -> Rgba {
        self.sample_face(0, at, footprint, sums)
    }

    /// 立方体の向き `direction` の標本。`around` は左上・右・下の画素の向き。
    ///
    /// # 契約
    /// - 後: 向きの面の中の標本。足跡は三つの向きを同じ面に写した差 @test(sake::guests d3d8cube::the_default_host_matches_windows)
    pub(super) fn sample_toward<F: Fn() -> [[f32; 3]; 3]>(&self, direction: [f32; 3], around: F, sums: Sums) -> Rgba {
        let face = cube::face(direction);
        let footprint = || {
            let [first, right, down] = around();
            Footprint { across: cube::slope(face, direction, [first, right]), down: cube::slope(face, direction, [first, down]) }
        };
        self.sample_face(face, cube::on_face(face, direction), footprint, sums)
    }

    /// 体積の座標 (`u`, `v`, `w`) の標本。`footprint` は画素の足跡、`around` は左上・右・下の画素の座標。
    ///
    /// # 契約
    /// - 後: 奥の面を選ぶか、二つの面を混ぜた標本。小さい段は三つの軸の変化の長さで選ぶ @test(sake::guests d3d8volume::the_default_host_matches_windows)
    pub(super) fn sample_solid<F: Fn() -> Footprint, A: Fn() -> [[f32; 3]; 3]>(&self, solid: &Solid<'_>, [u, v, w]: [f64; 3], (footprint, around): (F, A), sums: Sums) -> Rgba {
        let deep = f32::from(u16::clamped(solid.levels.first().map(Vec::len).absent_default(Absent::PastEnd)));
        let longest = || {
            let [[_, _, first], [_, _, right], [_, _, down]] = around();
            footprint().longest_deep([self.level.width, self.level.height].map(f32::from), [(right - first) * deep, (down - first) * deep])
        };
        // 奥の外の面は、どのテクセルも縁の色。
        let outside = Level::default();
        let read = |filter: Filter, at: usize| {
            let slices = solid.levels.get(at).or_else(|| solid.levels.first()).map(Vec::as_slice).absent_default(Absent::PastEnd);
            let depth = slices.len();
            let place = w * f64::from(u32::clamped(depth));
            let slice = |index: i32| solid.address.index(index, i32::clamped(depth)).and_then(|index| slices.get(host_len(index.unsigned_abs()))).absent(Absent::PastEnd, &outside);
            match filter {
                Filter::Point => self.nearest(slice(floor_i32((place * 64.0).round() / 64.0)), [u, v]),
                Filter::Linear | Filter::Anisotropic(_) => {
                    let (front, far) = step(place);
                    let is_real = !self.format.sums_whole() || self.address.contains(&Address::Border) || solid.address == Address::Border;
                    self.trilinear([slice(front), slice(front.saturating_add(1))], [u, v], (far, is_real))
                }
            }
        };
        self.mipped(longest, read, sums)
    }

    /// 手前と奥の面 `slices` の座標 (`u`, `v`) の、隣り合う八つのテクセルの混ぜ。`far` は奥の面の割合 ([`STEPS`] が全て) (D3D8.VOLUME.LINEAR)。
    ///
    /// # 契約
    /// - 後: 奥、縦、横の順に混ぜる。整数で和を作らない形式か縁の色を読むことがあれば単精度、他は 1/128 の刻みの整数で、混ぜるたびに切り捨てる @test(sake::guests d3d8volume::the_default_host_matches_windows)
    fn trilinear(&self, slices: [&Level<'_>; 2], [u, v]: [f64; 2], (far, is_real): (i32, bool)) -> Weighted {
        let [front, back] = slices;
        let ((left, right_part), (top, below_part)) = (step(u * f64::from(front.width.max(back.width))), step(v * f64::from(front.height.max(back.height))));
        let (right, bottom) = (left.saturating_add(1), top.saturating_add(1));
        // 手前の四つ、奥の四つの順で、それぞれ左上・右上・左下・右下。
        let corners = [(front, left, top), (front, right, top), (front, left, bottom), (front, right, bottom), (back, left, top), (back, right, top), (back, left, bottom), (back, right, bottom)];
        let parts = [right_part, below_part, far].map(i32::unsigned_abs);
        if is_real {
            let [x, y, z] = parts.map(|part| low_f32(part) / low_f32(STEPS.unsigned_abs()));
            let texels = corners.map(|(level, column, row)| self.real(level, column, row));
            return Weighted::Real(std::array::from_fn(|lane| {
                let of = |texel: Rgba| {
                    let [r, g, b, a] = texel;
                    [r, g, b, a].get(lane).copied().absent_default(Absent::PastEnd)
                };
                let [a, b, c, d, e, f, g, h] = texels.map(of);
                along(along(along(a, e, z), along(c, g, z), y), along(along(b, f, z), along(d, h, z), y), x)
            }));
        }
        let [x, y, z] = parts;
        let mix = |near: u32, next: u32, part: u32| near.saturating_mul(STEPS.unsigned_abs().saturating_sub(part)).saturating_add(next.saturating_mul(part)) .checked_div(STEPS.unsigned_abs()).absent(Absent::DividedByZero, 0);
        let texels = corners.map(|(level, column, row)| self.whole(level, column, row));
        Weighted::Whole(std::array::from_fn(|lane| {
            let of = |texel: Rgba<u8>| {
                let [r, g, b, a] = texel;
                u32::from([r, g, b, a].get(lane).copied().absent_default(Absent::PastEnd)).saturating_mul(FINE)
            };
            let [a, b, c, d, e, f, g, h] = texels.map(of);
            mix(mix(mix(a, e, z), mix(c, g, z), y), mix(mix(b, f, z), mix(d, h, z), y), x).saturating_mul(WHOLE / FINE)
        }))
    }

    /// 面 `face` の座標 `at` の標本。平らなテクスチャは面 0 だけを持つ。
    ///
    /// # 契約
    /// - 後: 冒頭の規則の割合 @test(sake::guests d3d8scene::the_default_host_matches_windows) @test(sake::guests d3d8cube::the_default_host_matches_windows)
    fn sample_face<F: Fn() -> Footprint>(&self, face: usize, at: [f64; 2], footprint: F, sums: Sums) -> Rgba {
        let side = match &self.body {
            Body::Cube(around) => face.checked_sub(1).and_then(|face| around.get(face)),
            Body::Flat | Body::Volume(_) => None,
        };
        let (largest, smaller) = side.map(|side| (&side.level, side.smaller.as_slice())).absent(Absent::Omitted, (&self.level, self.smaller.as_slice()));
        let size = [self.level.width, self.level.height].map(f32::from);
        let axis = match self.filter {
            Filter::Anisotropic(most) => Some(footprint().axis(size, most)),
            Filter::Point | Filter::Linear => None,
        };
        let longest = || axis.map(|axis| axis.minor).absent_with(Absent::Omitted, || footprint().longest(size));
        let sampled = |filter: Filter, level: &Level<'_>| match (filter, axis) {
            (Filter::Point, _) => self.nearest(level, at),
            (Filter::Anisotropic(_), Some(axis)) => spread(self, level, at, &axis),
            (Filter::Linear | Filter::Anisotropic(_), _) => self.weighted(level, at),
        };
        let held = |index: usize| index.checked_sub(1).and_then(|index| smaller.get(index)).absent(Absent::PastEnd, largest);
        self.mipped(longest, |filter, level| sampled(filter, held(level)), sums)
    }

    /// 足跡の長さの二乗 `longest` の選ぶ段を、段の番号と取り方から標本を作る `read` で読んで混ぜる。
    ///
    /// # 契約
    /// - 後: [`Mips::seat`] の段と次の段の混ぜ。縮める画素は小さい段の取り方で読む @test(sake::guests d3d8mip::the_default_host_matches_windows) @test(sake::guests d3d8volume::the_default_host_matches_windows)
    fn mipped<L: Fn() -> f32, R: Fn(Filter, usize) -> Weighted>(&self, longest: L, read: R, sums: Sums) -> Rgba {
        let seat = self.mips.map(|mips| mips.seat(longest()));
        let Seat { level, part, shrunk } = seat.absent_default(Absent::Omitted);
        let filter = self.mips.filter(|_| shrunk).map(|mips| mips.filter).absent(Absent::Omitted, self.filter);
        read(filter, level).mixed((part != 0).then(|| read(filter, level.saturating_add(1))), part, sums)
    }
}

/// 左上・右上・左下・右下の値 `corners` を、縦の二組を重み `down` で混ぜてから、横に重み `across` で混ぜた値。
///
/// # 契約
/// - 後: 単精度の [`along`] を三度重ねた値 @test(sake::guests d3d8scene::the_default_host_matches_windows) @test(sake::guests d3d9format::the_default_host_matches_windows)
pub(crate) fn bilinear([near, next, under, last]: [Rgba; 4], [across, down]: [f32; 2]) -> Rgba {
    let mix = |a: Rgba, b: Rgba, t: f32| {
        let ([ar, ag, ab, aa], [br, bg, bb, ba]) = (a, b);
        [along(ar, br, t), along(ag, bg, t), along(ab, bb, t), along(aa, ba, t)]
    };
    mix(mix(near, under, down), mix(next, last, down), across)
}
