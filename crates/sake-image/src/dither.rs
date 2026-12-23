//! ディザと透明度のしきい値のある変換 (IWICFormatConverter)。
//!
//! 全て Windows 実機 (guest/wicdither.golden・guest/wicgrid.golden・guest/wicspread.golden) で測った。
//! - 並べるディザは、絵の中の位置で決まる模様を使う。ハーフトーンのパレットの 8 ビットの索引と、16 ビットに詰めた三色 (4x4 だけ) に働く。
//! - 誤差を散らすディザは、偶数の行を右から、奇数の行を左からたどり、最も近い色との差を 7・3・5・1 の割合で隣と次の行へ渡す。
//! - しきい値より透明な画素は、索引では透明な黒に最も近い色、白黒と 2・4 ビットの灰色では 0 になる。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

pub(crate) mod pattern;

use self::pattern::{Cube, packed_offset};
use crate::convert::{Conversion, Read, Refused, Write, pack};
use crate::linear::{Curve, whole};
use crate::palette::{BLACK, Nearest, Palette, Pixel, Predefined, square};
use crate::place::index;
use crate::{Depth, Format};

pub use self::pattern::Pattern;

/// ディザの種類 (WICBitmapDitherType)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dither {
    /// 最も近い色。
    None,
    /// 並べるディザ。
    Ordered(Pattern),
    /// 誤差を散らす。
    Spread,
}

impl Dither {
    /// WICBitmapDitherType の値のディザ。
    ///
    /// # 契約
    /// - 拒む: 9 以上は `None`
    /// - 後: 0 は無し、1〜7 は並べる模様、8 は誤差を散らす @kani(dither_types_are_numbered)
    ///
    /// 篩型で絞らない: 値はどれでも (拒む)
    #[must_use]
    #[flux_rs::spec(fn(u32) -> Option<Self>)]
    pub const fn of(value: u32) -> Option<Dither> {
        Some(match value {
            0 => Dither::None,
            1 => Dither::Ordered(Pattern::Bayer4),
            2 => Dither::Ordered(Pattern::Bayer8),
            3 => Dither::Ordered(Pattern::Bayer16),
            4 => Dither::Ordered(Pattern::Spiral4),
            5 => Dither::Ordered(Pattern::Spiral8),
            6 => Dither::Ordered(Pattern::Dual4),
            7 => Dither::Ordered(Pattern::Dual8),
            8 => Dither::Spread,
            _ => return None,
        })
    }
}

/// 透明度のしきい値 (0〜100 の百分率) を、それより小さい透明度の画素を透明にする値にする。
///
/// # 契約
/// - 拒む: 0 から 100 の外と、数でない値は `None`
/// - 後: 255 倍の百分の一を四捨五入した値 @kani(thresholds_round_to_bytes)
///
/// 篩型で絞らない: 浮動小数の範囲は篩型で書けない
#[must_use]
#[flux_rs::spec(fn(f64) -> Option<u8>)]
pub fn clear_below(threshold: f64) -> Option<u8> {
    if !(0.0..=100.0).contains(&threshold) {
        return None;
    }
    let [byte, ..] = whole(threshold * 255.0 / 100.0 + 0.5).to_le_bytes();
    Some(byte)
}

/// 次の行へ渡す誤差。変換器ごとに持ち、続きの行の写しへ引き継ぐ。
#[derive(Clone, Debug, Default)]
pub struct Errors {
    /// 続けて写せる行。
    next: Option<u32>,
    /// 写す矩形の左端の一つ前から並ぶ、画素ごとの誤差の 16 倍 (青・緑・赤)。
    cells: Vec<[i32; 3]>,
}

/// 誤差を散らすときの、色の選び方。
#[derive(Clone, Debug)]
struct Spreading {
    /// 最も近い色の表。
    nearest: Nearest,
    /// 番目から色への表。
    colors: Vec<Pixel>,
    /// 灰色へ変えるなら、その曲線。
    gray: Option<Box<Curve>>,
}

/// 画素の値の決め方。
#[derive(Clone, Debug)]
enum Style {
    /// 画素だけで決まる。
    Plain(Write),
    /// ハーフトーンの三原色の段を模様で選ぶ。
    Cube(Pattern, Cube),
    /// 16 ビットに詰める前に模様を足す。
    Packed(Write),
    /// 誤差を散らす。
    Spread(Depth, Box<Spreading>),
}

/// 位置によって答えの変わる変換。
#[derive(Clone, Debug)]
struct Placed {
    read: Read,
    style: Style,
    /// 透明にする画素の透明度の上限 (含まない) と、その値。
    clear: Option<(u8, u8)>,
}

/// 変換の道。
#[derive(Clone, Debug)]
enum Route {
    /// 画素だけで決まる変換。
    Plain(Conversion),
    /// 位置か前の行によって変わる変換。
    Placed(Box<Placed>),
}

/// 変換の頼み方。
#[derive(Clone, Copy, Debug)]
pub struct Order<'a> {
    /// 元の形式。
    pub from: Format,
    /// 元の絵のパレット (索引の形式のとき)。
    pub source: Option<&'a Palette>,
    /// 先の形式。
    pub to: Format,
    /// 先のパレット (索引の形式のとき)。
    pub target: Option<&'a Palette>,
    /// ディザ。
    pub dither: Dither,
    /// 透明にする画素の透明度の上限 (含まない)。0 なら透明にしない。
    pub clear: u8,
}

/// ディザとしきい値のある変換器。
#[derive(Clone, Debug)]
pub struct Converting {
    from: Format,
    to: Format,
    route: Route,
}

/// 透明な黒に最も近い色の番目。
///
/// # 契約
/// - 後: 四つの成分の二乗の和が最も小さい最初の番目。色が無ければ 0 @test(clear_pixels_take_the_entry_nearest_to_nothing)
///
/// 篩型で絞らない: パレットはどれでも
#[flux_rs::spec(fn(&Palette, Depth) -> u8)]
fn clearest(palette: &Palette, depth: Depth) -> u8 {
    let (mut best, mut least) = (0, u32::MAX);
    for (at, color) in (0..=depth.mask()).zip(palette.colors()) {
        let [blue, green, red, alpha] = color.to_le_bytes();
        let far = square(blue, 0).wrapping_add(square(green, 0)).wrapping_add(square(red, 0)).wrapping_add(square(alpha, 0));
        if far < least {
            (best, least) = (at, far);
        }
    }
    best
}

/// 誤差の 7/16・3/16・5/16・1/16 の、16 倍の値。
///
/// # 契約
/// - 前: 誤差は -255 から 255
/// - 後: 和は誤差の 16 倍 @kani(errors_are_handed_on_whole)
///
/// 篩型で絞らない: 誤差はどの値でも (桁あふれは回る)
#[flux_rs::spec(fn([i32; _]) -> [[i32; _]; _])]
fn shares(error: [i32; 3]) -> [[i32; 3]; 4] {
    [error.map(|e| e.wrapping_mul(7)), error.map(|e| e.wrapping_mul(3)), error.map(|e| e.wrapping_mul(5)), error]
}

/// 三つの成分ごとの和。
///
/// # 契約
/// - 後: 成分ごとの和 @kani(errors_are_handed_on_whole)
///
/// 篩型で絞らない: 値はどれでも (桁あふれは回る)
#[flux_rs::spec(fn([i32; _], [i32; _]) -> [i32; _])]
const fn sum([a, b, c]: [i32; 3], [d, e, f]: [i32; 3]) -> [i32; 3] {
    [a.wrapping_add(d), b.wrapping_add(e), c.wrapping_add(f)]
}

/// 誤差を足した成分。
///
/// # 契約
/// - 後: 16 倍の誤差を 16 で割って切り捨てて足し、0〜255 に切り詰めた値 @kani(corrected_values_stay_bytes)
///
/// 篩型で絞らない: 値はどれでも (切り詰める)
#[flux_rs::spec(fn(u8, i32) -> u8)]
fn corrected(value: u8, error: i32) -> u8 {
    let [byte, ..] = i32::from(value).wrapping_add(error >> 4).clamp(0, 255).to_le_bytes();
    byte
}

/// 二つの成分の差。
///
/// # 契約
/// - 後: -255 から 255 の差 @kani(corrected_values_stay_bytes)
///
/// 篩型で絞らない: 全ての値を受ける
#[flux_rs::spec(fn(u8, u8) -> i32)]
fn apart(shown: u8, chosen: u8) -> i32 {
    i32::from(shown).wrapping_sub(i32::from(chosen))
}

impl Spreading {
    /// 一行の画素の番目を決め、誤差を次の行へ渡す。`backward` なら右から。
    ///
    /// 誤差の並びは一つだけで、読んだ所へ次の行の分を書く。行の右の外の四つは、行の始めに 0 にする。
    ///
    /// # 契約
    /// - 後: 画素ごとの番目 @test(errors_spread_as_measured) @test(sake::guests wicspread::the_default_host_matches_windows)
    /// - 変える: cells
    ///
    /// 篩型で絞らない: 全ての画素を受ける
    #[flux_rs::spec(fn(&Self, &mut Vec<[i32; _]>, &[[u8; _]], bool) -> Vec<u8>)]
    fn row(&self, cells: &mut Vec<[i32; 3]>, pixels: &[Pixel], backward: bool) -> Vec<u8> {
        let edge = pixels.len().saturating_add(1);
        if cells.len() < edge.saturating_add(4) {
            cells.resize(edge.saturating_add(4), [0; 3]);
        }
        for cell in cells.iter_mut().skip(edge).take(4) {
            *cell = [0; 3];
        }
        let mut chosen = vec![0; pixels.len()];
        let (mut carried, mut corner) = ([0; 3], [0; 3]);
        for step in 0..pixels.len() {
            let at = if backward { pixels.len().saturating_sub(step).saturating_sub(1) } else { step };
            let slot = at.saturating_add(1);
            let (Some(&pixel), Some(value), Some(cell)) = (pixels.get(at), chosen.get_mut(at), cells.get_mut(slot)) else { continue };
            let [blue, green, red, _] = pixel;
            let errors = sum(*cell, carried);
            let shown = match &self.gray {
                Some(curve) => [curve.gray(red, green, blue); 3],
                None => [blue, green, red],
            };
            let [blue, green, red] = [corrected(shown[0], errors[0]), corrected(shown[1], errors[1]), corrected(shown[2], errors[2])];
            *value = self.nearest.index([blue, green, red, u8::MAX]);
            let [b, g, r, _] = self.colors.get(usize::from(*value)).copied().unwrap_or(BLACK);
            let [ahead, behind, under, far] = shares([apart(blue, b), apart(green, g), apart(red, r)]);
            *cell = sum(under, corner);
            let passed = if backward { slot.saturating_add(1) } else { at };
            if let Some(cell) = cells.get_mut(passed) {
                *cell = sum(*cell, behind);
            }
            (carried, corner) = (ahead, far);
        }
        // 最後の画素の先の一つにも 1/16 を置く。右の外なら、次に広い行を続けたときに現れる。
        let past = if backward { 0 } else { edge };
        if let Some(cell) = cells.get_mut(past) {
            *cell = corner;
        }
        chosen
    }
}

impl Placed {
    /// 位置によって変わる変換を作る。画素だけで決まるなら `None`。
    ///
    /// # 契約
    /// - 拒む: 模様を受けない形式とパレットは `Refused::Pattern`、要るパレットが無ければその拒み。ディザもしきい値も効かない変換は `None`
    /// - 後: 読み方と値の決め方 @test(dithers_work_only_on_coarse_formats)
    #[flux_rs::spec(fn(Order) -> Result<Option<Self>, Refused>)]
    fn new(order: Order<'_>) -> Result<Option<Placed>, Refused> {
        let Order { from, source, to, target, dither, clear } = order;
        let (depth, gray) = match to {
            Format::BlackWhite => (Depth::One, Some(Predefined::BlackWhite)),
            Format::Gray2 => (Depth::Two, Some(Predefined::Gray4)),
            Format::Gray4 => (Depth::Four, Some(Predefined::Gray16)),
            Format::Index(depth) => (depth, None),
            Format::Bgr555 | Format::Bgr565 => {
                if dither != Dither::Ordered(Pattern::Bayer4) {
                    return Ok(None);
                }
                let style = Style::Packed(Write::new(to, None)?);
                return Ok(Some(Placed { read: Read::new(from, source)?, style, clear: None }));
            }
            Format::Gray8
            | Format::Gray16
            | Format::Bgr24
            | Format::Rgb24
            | Format::Bgr32
            | Format::Bgra32
            | Format::Pbgra32
            | Format::Rgb32
            | Format::Rgba32
            | Format::Prgba32
            | Format::Rgb48
            | Format::Rgba64
            | Format::Cmyk32
            | Format::Alpha8 => return Ok(None),
        };
        // 源の値がそのまま番目になるなら、どのディザでも写すだけ。
        if target.is_some_and(|palette| palette.names(from, to)) {
            return Ok(None);
        }
        let grays = gray.map(|kind| Palette::predefined(kind, false));
        let (palette, curve) = match &grays {
            Some(palette) => (palette, Some(Box::new(Curve::new()))),
            None => (target.ok_or(Refused::TargetPalette)?, None),
        };
        let index = if gray.is_some() { 0 } else { clearest(palette, depth) };
        let clear = (clear > 0).then_some((clear, index));
        let style = match dither {
            Dither::None if clear.is_none() => return Ok(None),
            Dither::None => Style::Plain(Write::new(to, target)?),
            Dither::Ordered(pattern) => {
                let cube = if to == Format::Index(Depth::Eight) { palette.kind().and_then(Cube::of) } else { None };
                Style::Cube(pattern, cube.ok_or(Refused::Pattern)?)
            }
            Dither::Spread => Style::Spread(depth, Box::new(Spreading { nearest: Nearest::new(palette, depth), colors: palette.pixels(), gray: curve })),
        };
        Ok(Some(Placed { read: Read::new(from, source)?, style, clear }))
    }

    /// `at` (列と行) から始まる一行を変える。
    ///
    /// # 契約
    /// - 後: 先の形式で詰めた画素。最後のバイトの端数のビットは変えない @test(errors_spread_as_measured) @test(patterns_follow_the_place)
    /// - 変える: errors、target
    ///
    /// 篩型で絞らない: 位置はどの値でも (模様は繰り返す)
    #[flux_rs::spec(fn(&Self, &mut Errors, (u32, u32), u32, &[u8], &mut [u8]))]
    fn row(&self, errors: &mut Errors, at: (u32, u32), width: u32, source: &[u8], target: &mut [u8]) {
        let mut pixels = vec![BLACK; index(width)];
        self.read.row(source, &mut pixels);
        let (x, y) = at;
        let (depth, mut values) = match &self.style {
            Style::Packed(write) => {
                for (pixel, step) in pixels.iter_mut().zip(0_u32..) {
                    // 幅が奇数の矩形の最後の画素は、矩形の三列目の模様を使う。
                    let lone = width & 1 == 1 && step.wrapping_add(1) == width;
                    let column = x.wrapping_add(if lone { 2 } else { step });
                    *pixel = packed_offset(*pixel, column, y, write.has_wide_green());
                }
                write.row(&pixels, target);
                return;
            }
            Style::Plain(Write::Small(depth, value)) => {
                let mut values = Vec::with_capacity(pixels.len());
                for pixel in &pixels {
                    values.push(value.of(*pixel));
                }
                (*depth, values)
            }
            Style::Plain(write) => {
                write.row(&pixels, target);
                return;
            }
            Style::Cube(pattern, cube) => {
                let mut values = Vec::with_capacity(pixels.len());
                for (pixel, step) in pixels.iter().zip(0_u32..) {
                    values.push(cube.index(*pattern, x.wrapping_add(step), y, *pixel));
                }
                (Depth::Eight, values)
            }
            Style::Spread(depth, spreading) => {
                if errors.next != Some(y) {
                    errors.cells.clear();
                }
                let values = spreading.row(&mut errors.cells, &pixels, y & 1 == 0);
                errors.next = y.checked_add(1);
                (*depth, values)
            }
        };
        if let Some((below, index)) = self.clear {
            for (value, &[_, _, _, alpha]) in values.iter_mut().zip(&pixels) {
                if alpha < below {
                    *value = index;
                }
            }
        }
        pack(depth, &values, target);
    }
}

impl Converting {
    /// 頼まれた変換。
    ///
    /// # 契約
    /// - 拒む: 要るパレットが無いか、模様を受けない形式とパレットなら断る @test(dithers_work_only_on_coarse_formats)
    /// - 後: 変換。同じ形式なら、ディザもしきい値も見ない @test(dithers_work_only_on_coarse_formats)
    #[flux_rs::spec(fn(Order) -> Result<Self, Refused>)]
    pub fn new(order: Order<'_>) -> Result<Converting, Refused> {
        let Order { from, source, to, target, .. } = order;
        let placed = if from == to { None } else { Placed::new(order)? };
        let route = match placed {
            Some(placed) => Route::Placed(Box::new(placed)),
            None => Route::Plain(Conversion::new(from, source, to, target)?),
        };
        Ok(Converting { from, to, route })
    }

    /// 元の形式。
    ///
    /// # 契約
    /// - 後: 作ったときの元の形式 @test(dithers_work_only_on_coarse_formats)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> Format)]
    pub const fn from(&self) -> Format {
        self.from
    }

    /// 先の形式。
    ///
    /// # 契約
    /// - 後: 作ったときの先の形式 @test(dithers_work_only_on_coarse_formats)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> Format)]
    pub const fn to(&self) -> Format {
        self.to
    }

    /// バイトをそのまま写す変換か。
    ///
    /// # 契約
    /// - 後: 同じ形式と、値が番目そのものになるパレットへの変換だけ真 @test(gray_palettes_keep_the_bytes)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub const fn copies(&self) -> bool {
        matches!(&self.route, Route::Plain(conversion) if conversion.copies())
    }

    /// `y` 行目から写すために、先に (左端の列から) たどる行の始まり。たどる行が無ければ `None`。
    ///
    /// # 契約
    /// - 拒む: 前の行を要らない変換と、前の写しの続きと、始めの行は `None`
    /// - 後: 誤差を散らす変換で、続きでない行からなら 0 行目から @test(skipped_rows_are_walked_again)
    ///
    /// 篩型で絞らない: 行はどの値でも
    #[must_use]
    #[flux_rs::spec(fn(&Self, &Errors, u32) -> Option<u32>)]
    pub fn lead(&self, errors: &Errors, y: u32) -> Option<u32> {
        let Route::Placed(placed) = &self.route else { return None };
        let walks = matches!(placed.style, Style::Spread(..)) && errors.next != Some(y) && y > 0;
        walks.then_some(0)
    }

    /// 前の行の誤差を引き継ぐか。引き継ぐなら、源は一行ずつ読む。
    ///
    /// # 契約
    /// - 後: 誤差を散らす変換だけ真 @test(skipped_rows_are_walked_again)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub fn carries(&self) -> bool {
        matches!(&self.route, Route::Placed(placed) if matches!(placed.style, Style::Spread(..)))
    }

    /// 絵の `at` (列と行) から始まる、詰めた一行の `width` 個の画素を変える。
    ///
    /// # 契約
    /// - 後: 先の形式で詰めた画素。足りない所は書かない @test(errors_spread_as_measured) @test(patterns_follow_the_place) @test(clear_pixels_take_the_entry_nearest_to_nothing)
    /// - 変える: errors、target
    ///
    /// 篩型で絞らない: 位置と幅はどの値でも
    #[flux_rs::spec(fn(&Self, &mut Errors, (u32, u32), u32, &[u8], &mut [u8]))]
    pub fn row(&self, errors: &mut Errors, at: (u32, u32), width: u32, source: &[u8], target: &mut [u8]) {
        match &self.route {
            Route::Plain(conversion) => conversion.row(width, source, target),
            Route::Placed(placed) => placed.row(errors, at, width, source, target),
        }
    }
}
