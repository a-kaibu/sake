//! 筆が画素ごとに置く色と位置の計算。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use crate::matrix::Matrix;
use crate::pixel::convert::{Alpha, premultiplied};
use crate::warp::{Quad, Spot, Warp};
use sake_geom::{Point, Size};
use sake_num::{Absent, OrAbsent as _};
use sake_raster::division::floor_div;
use sake_vector::real::Real;
use std::cmp::Ordering;
use std::ops::Range;

mod picture;

pub use picture::{Picture, Stretch, whole_shift};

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
/// 網かけの番号 `style` の形の 8 行。表に無い番号は空の形。
#[must_use]
pub fn mesh(style: u32) -> [u16; 8] {
    usize::try_from(style).ok().and_then(|style| MESHES.get(style)).copied().absent(Absent::NotFound, [0; 8])
}

/// 形 `rows` を左上の位置 `origin` から敷き詰めた、画素 `at` の濃さ (0 から 3)。
///
/// # 契約
/// - 後: 8 画素ごとに繰り返す濃さ @test(tiles_repeat_every_eight_pixels) @test(sake::guests gdipfill::the_default_host_matches_windows)
#[must_use]
pub fn mesh_level(rows: &[u16; 8], origin: Point<u32>, at: Point<u32>) -> u8 {
    let line = rows.get(usize::from(at.y.wrapping_sub(origin.y).to_le_bytes()[0] % 8)).copied().absent(Absent::PastEnd, 0);
    let across = u32::from(at.x.wrapping_sub(origin.x).to_le_bytes()[0] % 8);
    line.rotate_left(across.wrapping_mul(2).wrapping_add(2)).to_le_bytes()[0] & 3
}

/// 絵の筆の平行移動の、整数を一つずつ表せる大きさの境 (2^24)。
const FAR: Real = Real::from_bits(0x4b80_0000);

/// 不透明度を掛けない色 (ARGB) に不透明度を掛けた色。
///
/// # 契約
/// - 後: 色の三つの値は不透明度を超えず、不透明度は変わらない @test(covering_never_exceeds_the_alpha)
#[must_use]
pub fn covering(color: u32) -> u32 {
    let [blue, green, red, alpha] = color.to_le_bytes();
    u32::from_le_bytes([premultiplied(blue, Alpha(alpha)), premultiplied(green, Alpha(alpha)), premultiplied(red, Alpha(alpha)), alpha])
}

/// 画素の `full` 個の標本のうち、塗る `count` 個。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Samples {
    /// 塗る数。
    pub count: u32,
    /// 全ての数。
    pub full: u32,
}

impl Samples {
    /// 色 `color` を、塗る割合だけ薄めた色。
    ///
    /// # 契約
    /// - 後: 四つの値それぞれの、count / full 倍に一番近い整数 (同じ近さなら上)。全て塗れば `color` のまま @kani(gdiplus_shared_color) @test(sharing_grows_with_the_count)
    #[must_use]
    pub fn share(self, color: u32) -> u32 {
        let part = |value: u8| {
            let twice = u32::from(value).wrapping_mul(self.count).wrapping_mul(2).wrapping_add(self.full);
            let [low, ..] = twice.checked_div(self.full.wrapping_mul(2)).absent(Absent::DividedByZero, 0).to_le_bytes();
            low
        };
        u32::from_le_bytes(color.to_le_bytes().map(part))
    }
}

/// 線の色 `fore` と地の色 `back` を、線の濃さ `weight` / 256 で混ぜた値。
///
/// # 契約
/// - 後: 重みつきの和の、256 で割った整数の部分 @kani(gdiplus_mesh_shades)
fn between(fore: u8, back: u8, weight: u32) -> u8 {
    let sum = u32::from(fore).wrapping_mul(weight).wrapping_add(u32::from(back).wrapping_mul(256u32.wrapping_sub(weight)));
    let [_, high, ..] = sum.to_le_bytes();
    high
}

/// 光の強さで混ぜるときの、濃さ 234/256 の不透明度。
///
/// # 契約
/// - 後: 地の不透明度から線の不透明度へ、差の 32/35 だけ (地の側へ寄せた整数で) 動いた値 @kani(gdiplus_mesh_shades) @test(sake::guests gdipfill::the_default_host_matches_windows)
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

/// 網かけの線の色と地の色 (不透明度を掛けない ARGB)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hatching {
    /// 線の色。
    pub fore: u32,
    /// 地の色。
    pub back: u32,
}

impl Hatching {
    /// 濃さ 0 から 3 の色。
    ///
    /// # 契約
    /// - 後: 0 は地の色、3 は線の色、間は不透明度を掛けた色を混ぜた色。光の強さで混ぜるとき (`gamma`) は、濃さ 2 の不透明度だけ `dense_alpha` @test(shades_run_from_back_to_fore) @test(sake::guests gdipfill::the_default_host_matches_windows)
    #[must_use]
    pub fn shades(self, gamma: bool) -> [u32; 4] {
        let (fore, back) = (covering(self.fore), covering(self.back));
        let ([b, g, r, a], [blue, green, red, alpha]) = (fore.to_le_bytes(), back.to_le_bytes());
        let mixed = |weight: u32| [between(b, blue, weight), between(g, green, weight), between(r, red, weight), between(a, alpha, weight)];
        let [low, middle, high, even] = mixed(234);
        let dense = if gamma { dense_alpha(a, alpha) } else { even };
        [back, u32::from_le_bytes(mixed(64)), u32::from_le_bytes([low, middle, high, dense]), fore]
    }
}

/// 絵の一つの向きの並べ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tiling {
    /// 一枚おきに逆に並べる。
    pub folded: bool,
    /// 繰り返さない。
    pub once: bool,
}

impl Tiling {
    /// 幅 `length` で並べた絵の、位置 `at` の画素。
    ///
    /// # 契約
    /// - 拒む: 繰り返さない並べ方で絵の外なら `None`
    /// - 後: 絵の中の画素。折り返す並べ方では、一枚おきに逆に並ぶ @kani(gdiplus_tiled_places) @test(tiled_places_are_periodic)
    #[must_use]
    pub fn place(self, at: i64, length: u32) -> Option<u32> {
        let whole = i64::from(length);
        let sheet = floor_div(at, whole);
        if self.once && sheet != 0 {
            return None;
        }
        let inside = at.wrapping_sub(sheet.wrapping_mul(whole));
        let inside = if self.folded && sheet & 1 == 1 { whole.wrapping_sub(1).wrapping_sub(inside) } else { inside };
        u32::try_from(inside).ok().filter(|inside| *inside < length)
    }
}

