//! 筆が画素ごとに置く、不透明度を掛けた色。

#[cfg(kani)]
mod proofs;

use sake_ordered::BTreeMap;
use sake_geom::Point;
use sake_num::{Absent, OrAbsent as _};
use std::cmp::Ordering;
use std::ops::Range;

use sake_cpu::exec::MemFault;

use sake::end::End;
use sake::guest::host_len;
use sake::win::api::unsupported;
use crate::cases::GdiplusCase;
use sake::win::ctx::Ctx;
use sake_raster::division::floor_div;
use sake::win::env::abi::Batch;
use crate::Gdiplus;
use crate::brush::texture::Texture;
use crate::brush::{Brush, Hatch};
use sake_gdiplus_rules::pixel::convert::premultiplied;
use crate::image::sheet::{Plane, sheet_at};
use crate::matrix::Matrix;
use sake_gdiplus_rules::ramp::Ramp;
use sake_gdiplus_rules::warp::{Quad, Warp};
use sake_vector::real::Real;

/// 網かけの形の、線の濃さ。形ごとに 8 行で、行の左の画素から上の 2 ビットずつ、0 (地)、1 (64/256)、2 (234/256)、3 (線)。
const MESHES: [[u16; 8]; 53] = [
    [0xffff, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000],
    [0xc000, 0xc000, 0xc000, 0xc000, 0xc000, 0xc000, 0xc000, 0xc000],
    [0x9001, 0x6400, 0x1900, 0x0640, 0x0190, 0x0064, 0x0019, 0x4006],
    [0x4006, 0x0019, 0x0064, 0x0190, 0x0640, 0x1900, 0x6400, 0x9001],
    [0xffff, 0xc000, 0xc000, 0xc000, 0xc000, 0xc000, 0xc000, 0xc000],
    [0x9006, 0x6419, 0x1964, 0x0690, 0x0690, 0x1964, 0x6419, 0x9006],
    [0xc000, 0x0000, 0x0000, 0x0000, 0x00c0, 0x0000, 0x0000, 0x0000],
    [0xc000, 0x0000, 0x00c0, 0x0000, 0xc000, 0x0000, 0x00c0, 0x0000],
    [0xc0c0, 0x0000, 0x0c0c, 0x0000, 0xc0c0, 0x0000, 0x0c0c, 0x0000],
    [0xc0c0, 0x0c0c, 0xc0c0, 0x0c0c, 0xc0c0, 0x0c0c, 0xc0c0, 0x0c0c],
    [0xcccc, 0x3030, 0xcccc, 0x0303, 0xcccc, 0x3030, 0xcccc, 0x0303],
    [0xcccc, 0x3333, 0xcccc, 0x3303, 0xcccc, 0x3333, 0xcccc, 0x0333],
    [0xcccc, 0x3333, 0xcccc, 0x3333, 0xcccc, 0x3333, 0xcccc, 0x3333],
    [0xfcfc, 0x3333, 0xcfcf, 0x3333, 0xfcfc, 0x3333, 0xcfcf, 0x3333],
    [0x3f3f, 0xf3f3, 0x3f3f, 0xf3f3, 0x3f3f, 0xf3f3, 0x3f3f, 0xf3f3],
    [0x3f3f, 0xffff, 0xf3f3, 0xffff, 0x3f3f, 0xffff, 0xf3f3, 0xffff],
    [0xfcff, 0xffff, 0xfffc, 0xffff, 0xfcff, 0xffff, 0xfffc, 0xffff],
    [0xffff, 0xffff, 0xffff, 0xff3f, 0xffff, 0xffff, 0xffff, 0x3fff],
    [0xc0c0, 0x3030, 0x0c0c, 0x0303, 0xc0c0, 0x3030, 0x0c0c, 0x0303],
    [0x0303, 0x0c0c, 0x3030, 0xc0c0, 0x0303, 0x0c0c, 0x3030, 0xc0c0],
    [0xf0f0, 0x3c3c, 0x0f0f, 0xc3c3, 0xf0f0, 0x3c3c, 0x0f0f, 0xc3c3],
    [0x0f0f, 0x3c3c, 0xf0f0, 0xc3c3, 0x0f0f, 0x3c3c, 0xf0f0, 0xc3c3],
    [0xf003, 0xfc00, 0x3f00, 0x0fc0, 0x03f0, 0x00fc, 0x003f, 0xc00f],
    [0xc00f, 0x003f, 0x00fc, 0x03f0, 0x0fc0, 0x3f00, 0xfc00, 0xf003],
    [0xc0c0, 0xc0c0, 0xc0c0, 0xc0c0, 0xc0c0, 0xc0c0, 0xc0c0, 0xc0c0],
    [0xffff, 0x0000, 0x0000, 0x0000, 0xffff, 0x0000, 0x0000, 0x0000],
    [0x3333, 0x3333, 0x3333, 0x3333, 0x3333, 0x3333, 0x3333, 0x3333],
    [0xffff, 0x0000, 0xffff, 0x0000, 0xffff, 0x0000, 0xffff, 0x0000],
    [0xf0f0, 0xf0f0, 0xf0f0, 0xf0f0, 0xf0f0, 0xf0f0, 0xf0f0, 0xf0f0],
    [0xffff, 0xffff, 0x0000, 0x0000, 0xffff, 0xffff, 0x0000, 0x0000],
    [0x0000, 0x0000, 0xc0c0, 0x3030, 0x0c0c, 0x0303, 0x0000, 0x0000],
    [0x0000, 0x0000, 0x0303, 0x0c0c, 0x3030, 0xc0c0, 0x0000, 0x0000],
    [0xff00, 0x0000, 0x0000, 0x0000, 0x00ff, 0x0000, 0x0000, 0x0000],
    [0xc000, 0xc000, 0xc000, 0xc000, 0x00c0, 0x00c0, 0x00c0, 0x00c0],
    [0xc000, 0x00c0, 0x3000, 0x000c, 0x0300, 0x0003, 0x0c00, 0x0030],
    [0xcf03, 0x0f00, 0x000f, 0x03cf, 0xf3c0, 0xf000, 0x00f0, 0xc0f3],
    [0xc003, 0x300c, 0x0c30, 0x03c0, 0xc003, 0x300c, 0x0c30, 0x03c0],
    [0x0000, 0x03c0, 0x0c33, 0xf000, 0x0000, 0x03c0, 0x0c33, 0xf000],
    [0x0003, 0x000c, 0x0030, 0x00c0, 0x03c0, 0x0c30, 0x300c, 0xc003],
    [0xffff, 0xc000, 0xc000, 0xc000, 0xffff, 0x00c0, 0x00c0, 0x00c0],
    [0xc0c0, 0x3330, 0x0c0c, 0x3033, 0xc0c0, 0x0330, 0x0c0c, 0x3303],
    [0xcccc, 0x3333, 0xcccc, 0x3333, 0xff00, 0xff00, 0xff00, 0xff00],
    [0x0000, 0x0300, 0x00c0, 0x0300, 0x0000, 0xc000, 0x0003, 0xc000],
    [0xcccc, 0x0000, 0xc000, 0x0000, 0xc000, 0x0000, 0xc000, 0x0000],
    [0xc000, 0x0000, 0x0c0c, 0x0000, 0x00c0, 0x0000, 0x0c0c, 0x0000],
    [0x000f, 0xc030, 0x30c0, 0x0f00, 0x00f0, 0x000c, 0x0003, 0x0003],
    [0xffff, 0x3c3c, 0xffff, 0xc3c3, 0xffff, 0x3c3c, 0xffff, 0xc3c3],
    [0x3f3f, 0xc0c3, 0xc0ff, 0xc0ff, 0x3f3f, 0xc3c0, 0xffc0, 0xffc0],
    [0xffff, 0xc0c0, 0xc0c0, 0xc0c0, 0xffff, 0xc0c0, 0xc0c0, 0xc0c0],
    [0xc3c3, 0x3c3c, 0x3c3c, 0xc3c3, 0xc3c3, 0x3c3c, 0x3c3c, 0xc3c3],
    [0xff00, 0xff00, 0xff00, 0xff00, 0x00ff, 0x00ff, 0x00ff, 0x00ff],
    [0xc00c, 0x3030, 0x0cc0, 0x0300, 0x0cc0, 0x3030, 0xc00c, 0x0003],
    [0x0300, 0x0fc0, 0x3ff0, 0xfffc, 0x3ff0, 0x0fc0, 0x0300, 0x0000],
];
/// 網かけの形の一辺の画素。
const SIDE: u32 = 8;
/// 絵の筆の平行移動の、整数を一つずつ表せる大きさの境 (2^24)。
const FAR: Real = Real::from_bits(0x4b80_0000);

/// 不透明度を掛けない色 (ARGB) に不透明度を掛けた色。
fn covering(color: u32) -> u32 {
    let [blue, green, red, alpha] = color.to_le_bytes();
    u32::from_le_bytes([premultiplied(blue, alpha), premultiplied(green, alpha), premultiplied(red, alpha), alpha])
}

/// 色 `color` を、画素の `full` 個の標本のうち `count` 個だけ塗った色。
///
/// # 契約
/// - 後: 四つの値それぞれの、count / full 倍に一番近い整数 (同じ近さなら上)。全て塗れば `color` のまま @kani(gdiplus_shared_color)
///
/// 篩型で絞らない: 数は 64 までで、Kani が全ての値で確かめる
pub(super) fn shared_color(color: u32, count: u32, full: u32) -> u32 {
    let part = |value: u8| {
        let twice = u32::from(value).wrapping_mul(count).wrapping_mul(2).wrapping_add(full);
        let [low, ..] = twice.checked_div(full.wrapping_mul(2)).absent(Absent::DividedByZero, 0).to_le_bytes();
        low
    };
    u32::from_le_bytes(color.to_le_bytes().map(part))
}

/// 線の色 `fore` と地の色 `back` を、線の濃さ `weight` / 256 で混ぜた値。
///
/// # 契約
/// - 後: 重みつきの和の、256 で割った整数の部分 @kani(gdiplus_mesh_shades)
///
/// 篩型で絞らない: 濃さは表の値だけ
fn between(fore: u8, back: u8, weight: u32) -> u8 {
    let sum = u32::from(fore).wrapping_mul(weight).wrapping_add(u32::from(back).wrapping_mul(256u32.wrapping_sub(weight)));
    let [_, high, ..] = sum.to_le_bytes();
    high
}

/// 光の強さで混ぜるときの、濃さ 234/256 の不透明度。
///
/// # 契約
/// - 後: 地の不透明度から線の不透明度へ、差の 32/35 だけ (地の側へ寄せた整数で) 動いた値 @kani(gdiplus_mesh_shades) @test(sake::guests gdipfill::the_default_host_matches_windows)
///
/// 篩型で絞らない: 不透明度はどの値でも
fn dense_alpha(fore: u8, back: u8) -> u8 {
    let near = |gap: u8| u32::from(gap).wrapping_mul(32);
    let narrow = |value: u32| {
        let [low, ..] = value.to_le_bytes();
        low
    };
    match fore.cmp(&back) {
        Ordering::Greater => back.wrapping_add(narrow(near(fore.wrapping_sub(back)).wrapping_sub(1) / 35)),
        Ordering::Less => back.wrapping_sub(narrow((near(back.wrapping_sub(fore)) / 35).wrapping_add(1))),
        Ordering::Equal => back,
    }
}

/// 網かけの、濃さ 0 から 3 の色。
///
/// # 契約
/// - 後: 0 は地の色、3 は線の色、間は不透明度を掛けた色を混ぜた色。光の強さで混ぜるとき (`gamma`) は、濃さ 2 の不透明度だけ [`dense_alpha`] @test(sake::guests gdipfill::the_default_host_matches_windows)
///
/// 篩型で絞らない: 色はゲストの値でどの値でも
fn shades(fore: u32, back: u32, gamma: bool) -> [u32; 4] {
    let (fore, back) = (covering(fore), covering(back));
    let ([b, g, r, a], [blue, green, red, alpha]) = (fore.to_le_bytes(), back.to_le_bytes());
    let mixed = |weight: u32| [between(b, blue, weight), between(g, green, weight), between(r, red, weight), between(a, alpha, weight)];
    let [low, middle, high, even] = mixed(234);
    let dense = if gamma { dense_alpha(a, alpha) } else { even };
    [back, u32::from_le_bytes(mixed(64)), u32::from_le_bytes([low, middle, high, dense]), fore]
}

/// 幅 `length` で並べた絵の、位置 `at` の画素。
///
/// # 契約
/// - 拒む: 繰り返さない並べ方 (`once`) で絵の外なら `None`
/// - 後: 絵の中の画素。折り返す並べ方 (`folded`) では、一枚おきに逆に並ぶ @kani(gdiplus_tiled_places)
///
/// 篩型で絞らない: 位置はどの値でも
fn laid_at(at: i64, length: u32, (folded, once): (bool, bool)) -> Option<u32> {
    let whole = i64::from(length);
    let sheet = floor_div(at, whole);
    if once && sheet != 0 {
        return None;
    }
    let inside = at.wrapping_sub(sheet.wrapping_mul(whole));
    let inside = if folded && sheet & 1 == 1 { whole.wrapping_sub(1).wrapping_sub(inside) } else { inside };
    u32::try_from(inside).ok().filter(|inside| *inside < length)
}

/// 整数だけ動かした絵の並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Tiles {
    /// 筆の持つ絵の画素。不透明度を掛けた 32 ビットの色。
    plane: Plane,
    /// 横の並べ方: 折り返すか、繰り返さないか。
    across: (bool, bool),
    /// 縦の並べ方。
    down: (bool, bool),
    /// 絵の左上の位置。
    corner: (i32, i32),
}

/// 回したり拡大したりした絵の並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Turned {
    /// 筆の持つ絵の画素。不透明度を掛けた 32 ビットの色。
    plane: Plane,
    /// 横の並べ方: 折り返すか、繰り返さないか。
    across: (bool, bool),
    /// 縦の並べ方。
    down: (bool, bool),
    /// 描く先の画素から絵の中の位置への写し。
    warp: Warp,
}

/// 筆の色の決め方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Ink {
    /// 一色。
    Even(u32),
    /// 網かけ。
    Mesh {
        /// 形の 8 行 ([`MESHES`])。
        rows: [u16; 8],
        /// 濃さごとの色。
        shades: [u32; 4],
        /// 形の左上の位置。
        origin: [u32; 2],
    },
    /// 絵。
    Tiles(Tiles),
    /// 回した絵。
    Turned(Turned),
    /// 線のグラデーション。
    Ramp(Ramp),
    /// 色を決められない筆。塗りは GenericError で終わる。
    Void,
}

impl Ink {
    /// 筆 `brush` を、長さ 1 が `dots` 画素の面へ、原点 `origin` で塗る色。光の強さで混ぜるなら `gamma`。
    ///
    /// # 契約
    /// - 拒む: 道のグラデーションの筆は `PathGradientFill`、[`Warp::of`] の拒む行列の絵の筆は `TurnedTexture`、画素が表に無ければ内部の不変条件の違反
    /// - 後: 筆の色。行列を裏返せない線のグラデーションの筆は [`Ink::Void`] @test(sake::guests gdipgrad::the_default_host_matches_windows) @test(sake::guests gdipfill::the_default_host_matches_windows) @test(sake::guests gdiptile::the_default_host_matches_windows) @test(sake::guests gdipwarp::the_default_host_matches_windows)
    /// - 変える: なし
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 筆の欄はゲストの値でどの値でも
    pub(super) fn of(ctx: &Ctx<'_, '_, Gdiplus>, api: &'static str, brush: &Brush, (origin, gamma, dots): ([u32; 2], bool, Real)) -> Result<Ink, End> {
        match brush {
            Brush::Solid { color } => Ok(Ink::Even(covering(*color))),
            Brush::Hatch { hatch: Hatch { style, fore, back }, .. } => {
                let rows = usize::try_from(*style).ok().and_then(|style| MESHES.get(style)).copied().absent(Absent::NotFound, [0; 8]);
                Ok(Ink::Mesh { rows, shades: shades(*fore, *back, gamma), origin })
            }
            Brush::Texture(Texture { image, wrap, matrix }) => {
                let once = *wrap == 4;
                let (across, down) = ((matches!(wrap, 1 | 3), once), (matches!(wrap, 2 | 3), once));
                let plane = sheet_at(ctx, image.sheet)?.plane;
                if let Some(corner) = whole_shift(matrix).filter(|_| dots.equals(Real::ONE) && matches!(wrap, 0 | 4)) {
                    return Ok(Ink::Tiles(Tiles { plane, across, down, corner }));
                }
                let placed = Matrix::of(matrix.elements().map(|element| element * dots));
                let Some(warp) = Warp::of(&placed) else { return Err(unsupported(api, GdiplusCase::TurnedTexture)) };
                Ok(Ink::Turned(Turned { plane, across, down, warp }))
            }
            Brush::Line(line) => Ok(Ramp::of(line, dots).map(Ink::Ramp).absent(Absent::Declined, Ink::Void)),
            Brush::PathGradient(_) => Err(unsupported(api, GdiplusCase::PathGradientFill)),
        }
    }

    /// 行 `y` の画素 `columns` の色。
    ///
    /// # 契約
    /// - 拒む: 絵の筆の画素に触れられなければ `MemFault`
    /// - 後: 画素ごとの、不透明度を掛けた色。並べない所と [`Ink::Void`] は 0 @test(sake::guests gdipfill::the_default_host_matches_windows) @test(sake::guests gdiptile::the_default_host_matches_windows)
    /// - 変える: memory
    /// - 失敗: 変えうる memory — 読むために借りる。ゲストの状態は変えない
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&Self, &mut Batch, u32, Range<u32>) -> Result<Vec<u32>, MemFault>)]
    pub(super) fn row(&self, memory: &mut Batch<'_, '_>, y: u32, columns: Range<u32>) -> Result<Vec<u32>, MemFault> {
        match self {
            Ink::Even(color) => Ok(columns.map(|_| *color).collect()),
            Ink::Mesh { rows, shades, origin: [left, top] } => {
                let line = rows.get(host_len(y.wrapping_sub(*top) % SIDE)).copied().absent(Absent::PastEnd, 0);
                let shade = |x: u32| {
                    let level = line.rotate_left((x.wrapping_sub(*left) % SIDE).wrapping_mul(2).wrapping_add(2)) & 3;
                    shades.get(usize::from(level)).copied().absent(Absent::PastEnd, 0)
                };
                Ok(columns.map(shade).collect())
            }
            Ink::Tiles(tiles) => tiles.line(memory, y, columns),
            Ink::Turned(turned) => turned.line(memory, y, columns),
            Ink::Ramp(ramp) => Ok(ramp.line(y, columns)),
            Ink::Void => Ok(columns.map(|_| 0).collect()),
        }
    }
}

impl Tiles {
    /// 行 `y` の画素 `columns` の色。
    ///
    /// # 契約
    /// - 拒む: 画素に触れられなければ `MemFault`
    /// - 後: 画素ごとの絵の色。繰り返さない絵の外は 0 @test(sake::guests gdiptile::the_default_host_matches_windows)
    /// - 変える: memory
    /// - 失敗: 変えうる memory — 読むために借りる。ゲストの状態は変えない
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&Self, &mut Batch, u32, Range<u32>) -> Result<Vec<u32>, MemFault>)]
    fn line(&self, memory: &mut Batch<'_, '_>, y: u32, columns: Range<u32>) -> Result<Vec<u32>, MemFault> {
        let mut pixels = vec![0; self.plane.span(self.plane.width)];
        let Some(line) = laid_at(i64::from(y).wrapping_sub(i64::from(self.corner.1)), self.plane.height, self.down) else {
            return Ok(columns.map(|_| 0).collect());
        };
        memory.read(self.plane.place(0, line).0, &mut pixels)?;
        let (cells, _) = pixels.as_chunks::<4>();
        let color = |x: u32| {
            let at = laid_at(i64::from(x).wrapping_sub(i64::from(self.corner.0)), self.plane.width, self.across);
            at.and_then(|at| cells.get(host_len(at))).map(|cell| u32::from_le_bytes(*cell)).absent(Absent::PastEnd, 0)
        };
        Ok(columns.map(color).collect())
    }
}

impl Turned {
    /// 行 `y` の画素 `columns` の色。
    ///
    /// # 契約
    /// - 拒む: 画素に触れられなければ `MemFault`
    /// - 後: 画素ごとの、周りの 4 画素を混ぜた色。繰り返さない絵の外の画素は 0 として混ぜる @test(sake::guests gdipwarp::the_default_host_matches_windows)
    /// - 変える: memory
    /// - 失敗: 変えうる memory — 読むために借りる。ゲストの状態は変えない
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&Self, &mut Batch, u32, Range<u32>) -> Result<Vec<u32>, MemFault>)]
    fn line(&self, memory: &mut Batch<'_, '_>, y: u32, columns: Range<u32>) -> Result<Vec<u32>, MemFault> {
        let mut colors = Vec::new();
        // 読んだ絵の行。一本の走査線は、同じ行の画素を何度も拾う。
        let mut lines: BTreeMap<u32, Vec<u8>> = BTreeMap::new();
        for x in columns {
            let spot = self.warp.spot(Point { x, y });
            let mut four = [0_u32; 4];
            for (color, (right, below)) in four.iter_mut().zip([(0, 0), (1, 0), (0, 1), (1, 1)]) {
                let column = laid_at(i64::from(spot.column).wrapping_add(right), self.plane.width, self.across);
                let row = laid_at(i64::from(spot.row).wrapping_add(below), self.plane.height, self.down);
                if let (Some(column), Some(row)) = (column, row) {
                    let pixels = lines.entry(row).or_try_insert_with(|| {
                        let mut pixels = vec![0; self.plane.span(self.plane.width)];
                        memory.read(self.plane.place(0, row).0, &mut pixels).map(|()| pixels)
                    })?;
                    let (cells, _) = pixels.as_chunks::<4>();
                    *color = cells.get(host_len(column)).map(|cell| u32::from_le_bytes(*cell)).absent(Absent::PastEnd, 0);
                }
            }
            let [upper_left, upper_right, lower_left, lower_right] = four;
            colors.push(Quad { upper: [upper_left, upper_right], lower: [lower_left, lower_right] }.blended(spot));
        }
        Ok(colors)
    }
}

/// 移動を整数とみなす、整数からの距離の上の端 (1/64)。
const SNAP: Real = Real::from_bits(0x3c80_0000);

/// 行列 `matrix` が整数の平行移動とみなせるなら、その移動。
///
/// # 契約
/// - 拒む: 回転・拡大・ずらしがあるか、移動が整数から [`SNAP`] より遠いか、大きさが [`FAR`] 以上なら `None`
/// - 後: 横と縦の移動 @test(sake::guests gdiptile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 行列はゲストの値でどの値でも
fn whole_shift(matrix: &Matrix) -> Option<(i32, i32)> {
    let [m11, m12, m21, m22, dx, dy] = matrix.elements();
    let still = m11.equals(Real::ONE) && m22.equals(Real::ONE) && m12.equals(Real::ZERO) && m21.equals(Real::ZERO);
    let nearest = |value: Real| (value + Real::HALF).floored();
    let whole = |value: Real| value.abs().below(FAR) && !SNAP.below((Real::from_int(nearest(value)) - value).abs());
    if still && whole(dx) && whole(dy) { Some((nearest(dx), nearest(dy))) } else { None }
}
