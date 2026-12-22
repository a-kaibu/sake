//! 描画の関数: PatBlt・BitBlt・SetPixel・GetPixel・FillRect、原点、clip、GdiFlush。
//!
//! 描く範囲は装置の座標で、面の全体と clip の矩形の重なりへ切る。画素は DIB のメモリの行の帯を
//! 読み、書き換えて書き戻す (ゲストが直に書いた内容も、そのまま次の描画が見る)。ウィンドウの DC の
//! 画素は、ウィンドウのクライアントの面 (32 ビット、上から下への行) にある。

mod blend;
mod blit;
mod clip;
mod curve;
mod dib_blit;
mod line;
mod pixel;
mod polygon;
mod rect;
mod region;
mod scale_copy;
mod shape;

#[cfg(kani)]
mod proofs;

pub(super) use self::region::{fill_rgn, frame_rgn, invert_rgn, paint_rgn};
pub(super) use self::blend::{gdi_alpha_blend, gdi_transparent_blt};
pub(in crate::win) use self::blend::{alpha_blend, transparent_blt};
pub(super) use self::blit::*;
pub(in crate::win) use self::blit::fill_gradient;
pub(in crate::win) use self::dib_blit::stretch_di_bits;
pub(super) use self::clip::*;
pub(super) use self::curve::*;
pub(super) use self::dib_blit::*;
pub(super) use self::line::*;
pub(super) use self::pixel::*;
pub(super) use self::polygon::*;
pub(crate) use self::clip::{ClassBrush, erase_background};
pub(crate) use self::pixel::draw_bitmap;
pub(crate) use self::rect::{fill_rect, frame_rect, invert_rect};
pub(super) use self::shape::*;

use crate::win::cases::Gdi32Case;
use crate::guest::Va;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;
use crate::win::abi::{self, Guest};
use super::api::dc_ref_of;
use super::arc::{self, Extent};
use super::dcattr::undrawable;
use super::regions::{COMPLEXREGION, Mode, NULLREGION, SIMPLEREGION, combine_scanline, complexity, elliptic_rows, rounded_rows};
use super::entry::{hatch_raw, solid_raw, transferred};
use super::surface::{Area, Band, Depth, Layout, Quad, Region, Rgb, SRCCOPY, from_raw, rop3, to_raw, uses_pattern, uses_source};
use super::tile::{self, Cells, Reading};
use super::wide;
use super::Attributes;
use self::pixel::Mix;
use super::{Bitmap, Brush, DcState, Dib, Format, Hgdi, Surface, device, halftone};
use crate::end::End;
use crate::guest::host_len;
use crate::win::api::{FALSE, TRUE, unsupported};
use crate::win::user32::Hwnd;
use crate::win::{Reply, state};

/// CLR_INVALID。
const CLR_INVALID: u32 = 0xFFFF_FFFF;
/// PATCOPY の番号。
pub(super) const PATCOPY: u8 = 0xF0;
/// WHITENESS の番号。
const WHITENESS: u8 = 0xFF;
/// BLACKNESS の番号。
const BLACKNESS: u8 = 0x00;
/// FillRect のブラシのうち、システムの色の番号 (COLOR_* + 1) として扱われる値の上限。
const SYSTEM_COLORS: u32 = 0x1F;

/// 画素の置き場所: ゲストのメモリの DIB か、ウィンドウのクライアントの面 (sake の中の 32 ビットの
/// 上から下への行) か、装置のビットマップ (32 ビットの上から下への行として読み書きする)。
pub(super) enum Pixels {
    Guest(Dib),
    Window { hwnd: Hwnd, layout: Layout },
    Device { bitmap: Hgdi, layout: Layout, format: Format },
}

impl Pixels {
    /// # 契約
    /// - 後: DIB かウィンドウの面の並び
    pub(super) const fn layout(&self) -> Layout {
        match self {
            Pixels::Guest(dib) => dib.layout,
            Pixels::Window { layout, .. } | Pixels::Device { layout, .. } => *layout,
        }
    }

    /// # 契約
    /// - 後: DIB の色表 (ウィンドウの面は空)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(&Self) -> &[Quad])]
    pub(super) fn palette(&self) -> &[Quad] {
        match self {
            Pixels::Guest(dib) => &dib.palette,
            Pixels::Window { .. } | Pixels::Device { .. } => &[],
        }
    }
}

/// 描く先: DC の状態、画素、面とシステムの領域と clip の重なり。
pub(super) struct Target {
    pub dc: DcState,
    pub pixels: Pixels,
    pub clip: Region,
}

/// DC と、その DC が描く画素。
///
/// # 契約
/// - 拒む: DC でない、[`undrawable`] の設定の DC、既定の 1 ビットのビットマップを選んだ DC、画面の DC なら `End`。DC のウィンドウが無いか面の大きさが無ければ `End` (内部の不変条件の違反)
/// - 後: DC の写し、描く画素 (DIB の写しかウィンドウと並び)、面の全体をシステムの clip と DC の clip で切った領域
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<Gdi>, &str, u32) -> Result<Target, End>)]
pub(super) fn draw_target(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, handle: u32) -> Result<Target, End> {
    let current = dc_ref_of(ctx.dll(), api, handle)?;
    if let Some(case) = undrawable(current) {
        return Err(unsupported(api, case));
    }
    let pixels = match current.surface {
        Surface::Bitmap(bitmap) => match ctx.dll().bitmap(bitmap) {
            Some(Bitmap::Device(device)) => device_pixels(bitmap, device)?,
            _ => Pixels::Guest(ctx.dll().dib_of(current).ok_or(unsupported(api, Gdi32Case::DrawDefaultMonoBitmap))?.clone()),
        },
        Surface::Screen => return Err(unsupported(api, Gdi32Case::DrawToScreenDc)),
        Surface::Window(hwnd) => Pixels::Window { hwnd, layout: super::needs::window_layout(ctx, hwnd)? },
    };
    let clip = clipped(current, pixels.layout().bounds());
    Ok(Target { dc: current.without_clips(), pixels, clip })
}

/// DC が、作ったばかりの DC の既定の 1x1 のビットマップを選んでいるか。
///
/// 0 の幅か高さで作るビットマップもこの標準のビットマップになる。
///
/// # 契約
/// - 後: メモリ DC で、選んでいるビットマップが装置のビットマップでも DIB セクションでもなければ `true`。DC でなければ `false` @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: ハンドルはどの値でも (DC でなければ `false`)
#[flux_rs::spec(fn(&Gdi, u32) -> bool)]
pub(super) fn selects_default_bitmap(gdi: &Gdi, handle: u32) -> bool {
    let Some(dc) = gdi.dc_ref(Hgdi(handle)) else { return false };
    let Surface::Bitmap(bitmap) = dc.surface else { return false };
    !matches!(gdi.bitmap(bitmap), Some(Bitmap::Device(_))) && gdi.dib_of(dc).is_none()
}

/// 装置のビットマップの画素の置き場所 (32 ビットの上から下への行)。
///
/// # 契約
/// - 拒む: 並びを作れない大きさなら `End` (内部の不変条件の違反)
/// - 後: ビットマップのハンドル、32 ビットの上から下への並び、形式 @test(sake::guests devbitmap::the_default_host_matches_windows)
fn device_pixels(bitmap: Hgdi, device: &super::Device) -> Result<Pixels, End> {
    let height = device.height.cast_signed().checked_neg().ok_or(state("装置のビットマップの高さ"))?;
    let layout = Layout::new(device.width.cast_signed(), height, Depth::Rgb32).ok_or(state("装置のビットマップの並び"))?;
    Ok(Pixels::Device { bitmap, layout, format: device.format })
}

/// 面の全体 `bounds` を DC のシステムの clip と clip で切った領域。
///
/// # 契約
/// - 後: `bounds` とシステムの clip と DC の clip (在るもの) の重なり @test(the_gdi_scenario_matches_windows)
fn clipped(dc: &DcState, bounds: Area) -> Region {
    let mut clip = Region::rect(bounds);
    for limit in [&dc.system, &dc.clip].into_iter().flatten() {
        clip = clip.intersect_region(limit);
    }
    clip
}

/// クリップを保存・照会するときは、切った後でつながる帯を一つにする。
/// 描画だけなら帯をつなぎ直す必要はない。
///
/// # 契約
/// - 後: 領域と矩形の重なりを正規化したもの
fn clip_to_rect(region: &Region, rect: Area) -> Region {
    if region.areas().len() <= 1 {
        region.intersect(rect)
    } else {
        combine_scanline(region.areas(), &[rect], Mode::And)
    }
}

/// 面の大きさ。描画はできなくても読める (既定の 1x1 のビットマップでも)。
///
/// # 契約
/// - 拒む: 画面の DC、ウィンドウの面の大きさが分からなければ `End`
/// - 後: DC の面の範囲 (装置の座標)
/// - 変える: なし
/// - 失敗: 何も変えない
fn surface_bounds(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, current: &DcState) -> Result<Area, End> {
    let bounds = match current.surface {
        Surface::Bitmap(bitmap) => match ctx.dll().bitmap(bitmap) {
            Some(Bitmap::Device(device)) => Area { left: 0, top: 0, right: i64::from(device.width), bottom: i64::from(device.height) },
            Some(Bitmap::Dib(_)) => ctx.dll().dib_of(current).map_or(Area { left: 0, top: 0, right: 1, bottom: 1 }, |dib| dib.layout.bounds()),
            _ => Area { left: 0, top: 0, right: 1, bottom: 1 },
        },
        Surface::Screen => return Err(unsupported(api, Gdi32Case::ScreenDc)),
        Surface::Window(hwnd) => {
            super::needs::window_layout(ctx, hwnd)?.bounds()
        }
    };
    Ok(bounds)
}

/// DC が選んでいる装置のビットマップの、論理の点の画素の位置 (上の行からの番号)。
///
/// # 契約
/// - 拒む: DC が装置のビットマップを選んでいないか、[`undrawable`] の設定なら `None`
/// - 後: ビットマップのハンドルと、点が面と clip の中ならその画素の番号 @test(sake::guests devbitmap::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<Gdi>, u32, u32, u32) -> Option<(Hgdi, Option<usize>)>)]
fn device_point(ctx: &Ctx<'_, '_, Gdi>, handle: u32, x: u32, y: u32) -> Option<(Hgdi, Option<usize>)> {
    let dc = ctx.dll().dc_ref(Hgdi(handle)).filter(|dc| undrawable(dc).is_none())?;
    let bitmap = dc.bitmap()?;
    let Some(Bitmap::Device(device)) = ctx.dll().bitmap(bitmap) else { return None };
    let bounds = Area::at(0, 0, i64::from(device.width), i64::from(device.height));
    let (left, top) = dc.device(x.cast_signed(), y.cast_signed());
    if !clipped(dc, bounds).contains(left, top) {
        return Some((bitmap, None));
    }
    let index = top.checked_mul(i64::from(device.width)).and_then(|row| row.checked_add(left)).and_then(|index| usize::try_from(index).ok());
    Some((bitmap, index))
}

/// ROP の値の三項の番号。
///
/// # 契約
/// - 後: ROP の値の 3 バイト目 (三項の番号)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32) -> u8)]
const fn rop_code(rop: u32) -> u8 {
    let [_, _, code, _] = rop.to_le_bytes();
    code
}

/// 論理の左上と大きさを装置の矩形にする。負の幅・高さは扱わない。
///
/// # 契約
/// - 拒む: 負の幅か高さなら `End`
/// - 後: 論理の左上を装置の座標にし、その大きさの矩形
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&str, &DcState, u32, u32, u32, u32) -> Result<Area, End>)]
fn area(api: &'static str, dc: &DcState, x: u32, y: u32, width: u32, height: u32) -> Result<Area, End> {
    let (width, height) = (width.cast_signed(), height.cast_signed());
    if width < 0 || height < 0 {
        return Err(unsupported(api, Gdi32Case::NegativeWidthOrHeight));
    }
    let (left, top) = dc.device(x.cast_signed(), y.cast_signed());
    Ok(Area::at(left, top, i64::from(width), i64::from(height)))
}

/// ブラシの模様: 一色か、白黒のビットマップへの網かけ (装置の座標の x + y が偶数と奇数の画素の値) か、
/// 網かけのブラシ (8 ごとの並び。ブラシの原点だけずれる)。
#[derive(Clone)]
enum Pattern {
    Solid(u32),
    Checker([u32; 2]),
    /// 前景・背景・形 (0..=5)・ブラシの原点。
    Hatch { fore: u32, back: u32, style: u32, origin: [i32; 2] },
    /// ビットマップの模様 (上の行からの生の値・幅と高さ・ブラシの原点・塗る面の形式)。
    Tile { cells: Vec<u32>, size: [u32; 2], origin: [i32; 2], depth: Depth },
}

/// 塗る矩形の左の端と混ぜ方に合わせた模様。ビットマップの模様の並びはその二つで変わるので、画素の値はここからだけ読む。
struct Laid<'a> {
    pattern: &'a Pattern,
    /// 矩形の左の端。
    left: u32,
    /// 左の端の画素の、模様の行の中のバイトの位置 (ビットマップの模様だけ)。
    lead: u32,
}

impl Pattern {
    /// 装置の座標の矩形 `area` を `reading` の混ぜ方で塗る模様。
    ///
    /// # 契約
    /// - 拒む: 左の端が面の外なら `End` (内部の不変条件の違反)
    /// - 後: 左の端から [`tile::lead`] の位置で始まる模様 @test(sake::guests patphase::the_default_host_matches_windows) @test(sake::guests patmix::the_default_host_matches_windows) @test(sake::guests patshape::the_default_host_matches_windows)
    /// - 変える: なし
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 矩形はどの値でも (面の外は断る)
    #[flux_rs::spec(fn(&Self, Area, Reading) -> Result<Laid, End>)]
    fn laid(&self, area: Area, reading: Reading) -> Result<Laid<'_>, End> {
        let left = u32::try_from(area.left).map_err(|_| state("面の外の画素"))?;
        let lead = match self {
            Pattern::Tile { size: [width, _], origin: [from, _], depth, .. } => {
                // 8 ビットより浅い面では、混ぜ方によらず一つの読み方になる (guest/patshape.golden の indexed4)。
                let reading = if depth.bits() < 8 { Reading::Mixed } else { reading };
                tile::lead(left, *from, *width, cell_step(*depth), reading)
            }
            Pattern::Solid(_) | Pattern::Checker(_) | Pattern::Hatch { .. } => 0,
        };
        Ok(Laid { pattern: self, left, lead })
    }
}

impl Laid<'_> {
    /// # 契約
    /// - 後: 装置の座標 (`x`, `y`) の画素の模様の値 @test(sake::guests patphase::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, u32, u32) -> u32)]
    fn at(&self, x: u32, y: u32) -> u32 {
        match self.pattern {
            Pattern::Solid(value) => *value,
            Pattern::Checker([even, odd]) => if x.wrapping_add(y).is_multiple_of(2) { *even } else { *odd },
            Pattern::Hatch { fore, back, style, origin } => {
                // 実機 (guest/gdihatch.golden): 横は y≡3、縦は x≡4、ななめは x%8=y%8 と x%8+y%8=7。原点の分だけ引く。
                let x = x.wrapping_sub(origin[0].cast_unsigned()) % 8;
                let y = y.wrapping_sub(origin[1].cast_unsigned()) % 8;
                let line = match *style {
                    0 => y == 3,
                    1 => x == 4,
                    2 => x == y,
                    3 => x.wrapping_add(y) == 7,
                    4 => x == 4 || y == 3,
                    _ => x == y || x.wrapping_add(y) == 7,
                };
                if line { *fore } else { *back }
            }
            Pattern::Tile { cells, size: [width, height], origin: [_, top], depth } => {
                let step = cell_step(*depth);
                let row = host_len(tile::wrap(y, *top, *height)).wrapping_mul(host_len(*width));
                let at = self.lead.wrapping_add(x.wrapping_sub(self.left).wrapping_mul(step));
                tile::pixel(cells.get(row..).unwrap_or(&[]), at, *width, step)
            }
        }
    }
}

/// 模様の一画素のバイト数 (8 ビットより浅い面は、一画素を 1 と数える)。
///
/// # 契約
/// - 後: 24 ビットなら 3、16 ビットなら 2 のように、形式の幅のバイト数。8 ビット以下は 1 @test(sake::guests patphase::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 整数を受け取らない (形式は列挙)
#[flux_rs::spec(fn(Depth) -> u32)]
fn cell_step(depth: Depth) -> u32 {
    u32::from(depth.bits() / 8).max(1)
}

/// 塗る面の、色を選ぶ形式と色表。白黒の装置のビットマップは、黒と白の 2 色の面と同じに選ぶ。
struct Inks<'a> {
    depth: Depth,
    palette: &'a [Quad],
    /// 白黒の装置のビットマップか (面の生の値は番号でなく黒と白の色)。
    mono: bool,
}

impl<'a> Inks<'a> {
    /// # 契約
    /// - 後: 面 `pixels` の形式と色表。白黒の装置のビットマップは 1 ビットと黒・白の色表
    /// - 変える: なし
    fn of(pixels: &'a Pixels) -> Inks<'a> {
        if matches!(pixels, Pixels::Device { format: Format::Mono, .. }) {
            return Inks { depth: Depth::Indexed1, palette: &device::MONO_TABLE, mono: true };
        }
        Inks { depth: pixels.layout().depth(), palette: pixels.palette(), mono: false }
    }

    /// 選んだ生の値 `raw` の、面へ書く生の値。
    ///
    /// # 契約
    /// - 後: 白黒の装置のビットマップなら番号 0 が黒、他が白の 32 ビットの値。他は `raw` のまま @test(sake::guests dibdither::the_default_host_matches_windows)
    /// - 変える: なし
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, u32) -> u32)]
    const fn stored(&self, raw: u32) -> u32 {
        if !self.mono {
            return raw;
        }
        if raw == 0 { 0 } else { 0x00FF_FFFF }
    }
}

/// ビットマップのブラシ `tile` の、面 `inks` での画素の生の値。
///
/// # 契約
/// - 拒む: 文字の色と背景の色が違う DC の、2 色の面への 1 ビットの模様、`transferred` の拒む色、PALETTEINDEX などの文字と背景の色なら `End`
/// - 後: 2 色の面へは [`halftone::white`] で白か黒にして、色表のそれに近い方の番号。ただし文字の色と背景の色が同じなら、DIB は最も近い番号、白黒のビットマップは模様の白い画素 ([`tile::Painting`] の `whites`) だけが白。他は画素ごとの `transferred` の値で、32 ビットの面へは上の 8 ビットも写す @test(sake::guests dibdither::the_default_host_matches_windows) @test(sake::guests dibnear::the_default_host_matches_windows) @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 画素の値はどれでも (色表を引くか写すだけ)
#[flux_rs::spec(fn(&str, &tile::Tile, &Inks, &Attributes) -> Result<Vec<u32>, End>)]
fn tile_cells(api: &'static str, tile: &tile::Tile, inks: &Inks<'_>, attributes: &Attributes) -> Result<Vec<u32>, End> {
    // 文字の色と背景の色が同じ DC では、2 色の面への模様も網かけにならない (guest/dibdither.golden の inks)。
    let plain = attributes.text == attributes.background;
    match &tile.cells {
        Cells::Mono(whites) if inks.mono && plain => return Ok(whites.iter().map(|white| inks.stored(u32::from(*white))).collect()),
        Cells::Color(painting) if inks.mono && plain => return Ok(painting.whites.iter().map(|white| inks.stored(u32::from(*white))).collect()),
        Cells::Mono(_) | Cells::Color(_) if inks.depth == Depth::Indexed1 && !plain && tile.depth == Depth::Indexed1 => return Err(unsupported(api, Gdi32Case::MonoBrushToTwoColors)),
        Cells::Mono(_) | Cells::Color(_) => {}
    }
    let words = match &tile.cells {
        Cells::Color(painting) => painting.words.clone(),
        Cells::Mono(cells) => {
            let text = Rgb::from_colorref(attributes.text).ok_or(unsupported(api, Gdi32Case::PaletteTextColor))?;
            let back = Rgb::from_colorref(attributes.background).ok_or(unsupported(api, Gdi32Case::PaletteBackgroundColor))?;
            tile::painted(cells, text, back)
        }
    };
    // 32 ビットの面へは上の 8 ビットも写す (guest/bmpmake.golden の pattern.dib32)。
    if inks.depth == Depth::Rgb32 {
        return Ok(words);
    }
    let end = |color: Rgb| to_raw(color, inks.depth, inks.palette).ok_or(unsupported(api, Gdi32Case::DibEmptyColorTable));
    let (dark, light) = (end(device::BLACK)?, end(device::WHITE)?);
    let mut cells = Vec::with_capacity(words.len());
    let (mut x, mut y) = (0u32, 0u32);
    for word in words {
        let [blue, green, red, _] = word.to_le_bytes();
        let color = Rgb { red, green, blue };
        cells.push(if inks.depth == Depth::Indexed1 && !plain {
            inks.stored(if halftone::white(color, tile.depth, x, y) { light } else { dark })
        } else {
            transferred(color, tile.depth, inks.depth, inks.palette).map_err(|case| unsupported(api, case))?
        });
        x = x.wrapping_add(1);
        if x == tile.width {
            (x, y) = (0, y.wrapping_add(1));
        }
    }
    Ok(cells)
}

/// ブラシの色の、DIB の形式での模様。中空のブラシなら `None` (何も描かない。Windows 実機 guest/hollowfill.golden)。
///
/// # 契約
/// - 拒む: 色表が空の 8 ビット以下の DIB、`device::mono_brush` と [`tile_cells`] の拒む色なら `End`
/// - 後: ブラシの色の、画素の形式の生の値 (色表なら `solid_raw` と `hatch_raw` の番号)。白黒の装置のビットマップの一色は `device::mono_brush` の網かけ、模様は [`tile_cells`] の値
/// - 失敗: 何も変えない
fn pattern(gdi: &Gdi, api: &'static str, brush: Brush, pixels: &Pixels, attributes: &Attributes) -> Result<Option<Pattern>, End> {
    let inks = Inks::of(pixels);
    let raw = |color: Rgb| to_raw(color, Depth::Rgb32, &[]).ok_or(state("32 ビットの色"));
    let empty = unsupported(api, Gdi32Case::DibEmptyColorTable);
    Ok(Some(match brush {
        Brush::Solid(color) => {
            if inks.mono {
                let [even, odd] = device::mono_brush(api, color)?;
                Pattern::Checker([raw(even)?, raw(odd)?])
            } else {
                Pattern::Solid(solid_raw(color, inks.depth, inks.palette).ok_or(empty)?)
            }
        }
        Brush::Hollow => return Ok(None),
        Brush::Hatch(color, style) => {
            // 実機 (guest/gdihatch.golden): TRANSPARENT でも PatBlt では背景を塗る。
            let back = Rgb::from_colorref(attributes.background).ok_or(unsupported(api, Gdi32Case::PaletteBackgroundColor))?;
            let [fore, back] = hatch_raw(color, back, inks.depth, inks.palette).ok_or(empty)?;
            Pattern::Hatch { fore: inks.stored(fore), back: inks.stored(back), style, origin: attributes.brush_origin }
        }
        Brush::Tile(handle) => {
            let tile = gdi.tile(handle).ok_or(state("ブラシの模様が無い"))?;
            Pattern::Tile { cells: tile_cells(api, tile, &inks, attributes)?, size: [tile.width, tile.height], origin: attributes.brush_origin, depth: inks.depth }
        }
    }))
}

/// 矩形 `area` (面の中) を含む行の帯。
/// 一行だけの矩形なら、その列だけの帯 (SetPixel・GetPixel が行の全体を読み書きしない)。
///
/// # 契約
/// - 拒む: 面の外の行か列なら `End` (内部の不変条件の違反)
/// - 後: 一行だけなら矩形の列だけの帯、そうでなければ矩形の行の全体の帯
/// - 失敗: 何も変えない
fn band_of(pixels: &Pixels, area: Area) -> Result<Band, End> {
    let row = |value: i64| u32::try_from(value).map_err(|_| state("面の外の行"));
    let (top, bottom) = (row(area.top)?, row(area.bottom)?);
    let layout = pixels.layout();
    let band = if top.checked_add(1) == Some(bottom) { layout.span(top, row(area.left)?, row(area.right)?) } else { layout.band(top, bottom) };
    band.ok_or(state("面の外の行"))
}

/// 帯を読む。
///
/// # 契約
/// - 拒む: DIB の位置があふれるか、読めなければ `End` (内部の不変条件の違反)
/// - 後: DIB ならゲストのメモリの帯、ウィンドウなら面の帯 (まだ描いていない面は 0)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Pixels, Band) -> Result<Vec<u8>, End>)]
fn read_target_band(ctx: &mut Ctx<'_, '_, Gdi>, pixels: &Pixels, band: Band) -> Result<Vec<u8>, End> {
    match pixels {
        Pixels::Guest(dib) => {
            let at = dib.bits.get().checked_add(band.offset).ok_or(state("DIB の位置"))?;
            abi::read_vec(ctx.core().process, ctx.env(), Va::new(at), host_len(band.len)).or_none()?.ok_or(state("DIB のメモリを読めない"))
        }
        Pixels::Window { hwnd, .. } => {
            super::needs::read_window(ctx, *hwnd, band_range(band)?)
        }
        Pixels::Device { bitmap, .. } => {
            let Some(Bitmap::Device(device)) = ctx.dll().bitmap(*bitmap) else { return Err(state("装置のビットマップが無い")) };
            let range = band_range(band)?;
            let mut bytes = Vec::with_capacity(range.len());
            let first = range.start / 4;
            for (at, color) in device.pixels.get(first..range.end / 4).ok_or(state("装置のビットマップの外の帯"))?.iter().enumerate() {
                bytes.extend_from_slice(&[color.blue, color.green, color.red, device.spare_of(first.saturating_add(at))]);
            }
            Ok(bytes)
        }
    }
}

/// 帯の面の中のバイトの範囲。
///
/// # 契約
/// - 拒む: 帯の終わりがあふれれば `End`
/// - 後: 帯の先頭から長さだけのバイトの範囲
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(Band) -> Result<core::ops::Range<usize>, End>)]
fn band_range(band: Band) -> Result<core::ops::Range<usize>, End> {
    let start = host_len(band.offset);
    Ok(start..start.checked_add(host_len(band.len)).ok_or(state("帯の長さ"))?)
}

/// 帯を書き戻す。
///
/// # 契約
/// - 拒む: DIB の位置があふれるか書けない、ウィンドウが無いか面の外の帯なら `End` (内部の不変条件の違反)
/// - 後: DIB ならゲストのメモリへ、ウィンドウなら面 (足りなければ並びの大きさへ 0 で伸ばす) へ帯を書き、描いた印を付けた
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中か、面を伸ばした後で止まる
/// - 順序: 面を伸ばしてから帯を書き、描いた印を付ける
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Pixels, Band, &[u8]) -> Result<(), End>)]
fn write_band(ctx: &mut Ctx<'_, '_, Gdi>, pixels: &Pixels, band: Band, bytes: &[u8]) -> Result<(), End> {
    match pixels {
        Pixels::Guest(dib) => {
            let at = dib.bits.get().checked_add(band.offset).ok_or(state("DIB の位置"))?;
            if abi::write_bytes(ctx.core().process, ctx.env(), Va::new(at), bytes).or_none()?.is_some() { Ok(()) } else { Err(state("DIB のメモリへ書けない")) }
        }
        Pixels::Window { hwnd, .. } => {
            let range = band_range(band)?;
            super::needs::draw_window(ctx, *hwnd, |surface| {
                surface.get_mut(range).ok_or(state("面の外の帯"))?.copy_from_slice(bytes);
                Ok(())
            })
        }
        Pixels::Device { bitmap, format, .. } => {
            let range = band_range(band)?;
            let device = ctx.dll_mut().device_mut(*bitmap).ok_or(state("装置のビットマップが無い"))?;
            let slots = device.pixels.get_mut(range.start / 4..range.end / 4).ok_or(state("装置のビットマップの外の帯"))?;
            for (slot, &[blue, green, red, _]) in slots.iter_mut().zip(bytes.as_chunks::<4>().0) {
                let color = Rgb { red, green, blue };
                // 白黒のビットマップへ書けるのは白か黒だけ (ブラシは丸めてあり、色の転送元は BitBlt が拒む)。
                if *format == Format::Mono && color != device::WHITE && color != device::BLACK {
                    return Err(state("白黒のビットマップへの白と黒でない画素"));
                }
                *slot = color;
            }
            device.write_spare(range.start / 4, bytes);
            Ok(())
        }
    }
}

/// 面の中の空でない矩形 `area` の各画素を `pixel(x, y, 転送先)` の値にする。
///
/// # 契約
/// - 拒む: `pixel` が拒めばそれ。帯を読み書きできなければ `End`
/// - 後: 矩形の各画素を、行の順に `pixel(x, y, 今の値)` の値にして帯を書き戻した
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 帯を読むために借りるか、書く途中で止まる。`pixel` が拒めば書き戻さない
/// - 順序: 帯を全て読み、全ての画素を決めてから一度に書き戻す
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn<F>(&mut Ctx<Gdi>, &Pixels, Area, F) -> Result<(), End>)]
pub(super) fn paint<F: FnMut(u32, u32, u32) -> Result<u32, End>>(ctx: &mut Ctx<'_, '_, Gdi>, pixels: &Pixels, area: Area, mut pixel: F) -> Result<(), End> {
    let band = band_of(pixels, area)?;
    let mut bytes = read_target_band(ctx, pixels, band)?;
    let coord = |value: i64| u32::try_from(value).map_err(|_| state("面の外の画素"));
    let (left, right) = (coord(area.left)?, coord(area.right)?);
    let mut row = Vec::new();
    for y in coord(area.top)?..coord(area.bottom)? {
        band.read_row(&bytes, y, left..right, &mut row).ok_or(state("帯の外の画素"))?;
        for (x, value) in (left..right).zip(row.iter_mut()) {
            *value = pixel(x, y, *value)?;
        }
        band.write_row(&mut bytes, y, left, &row).ok_or(state("帯の外の画素"))?;
    }
    write_band(ctx, pixels, band, &bytes)
}

/// ホストが持つカラー装置ビットマップの矩形を一色にする。`top` は塗った後の上の 8 ビット。
///
/// # 契約
/// - 前: `pixels` と `bitmap` は同じ装置ビットマップ。 `area` は clip 後の空でない矩形
/// - 拒む: 帯か列の範囲が面の外、またはビットマップが無ければ `End`
/// - 後: 矩形の画素だけ `color` にし、上の 8 ビットを `top` として覚える。ゲストの DIB やウィンドウの状態には触れない
/// - 変える: gdi
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 矩形はどの値でも (面の外は断る)
#[flux_rs::spec(fn(&mut Gdi, &Pixels, Hgdi, Area, Rgb, u8) -> Result<(), End>)]
fn fill_color_device(gdi: &mut Gdi, pixels: &Pixels, bitmap: Hgdi, area: Area, color: Rgb, top: u8) -> Result<(), End> {
    // 従来の読み書きと同じ帯を先に検査する。一行だけの帯は既に必要な列に切られている。
    let band = band_range(band_of(pixels, area)?)?;
    let cells = band.start / 4..band.end / 4;
    let width = host_len(pixels.layout().width());
    let col = |value: i64| usize::try_from(value).map_err(|_| state("面の外の画素"));
    let (stride, columns) = if area.top.checked_add(1) == Some(area.bottom) { (cells.len(), 0..cells.len()) } else { (width, col(area.left)?..col(area.right)?) };
    if stride == 0 || columns.start >= columns.end || columns.end > stride || !cells.len().is_multiple_of(stride) {
        return Err(state("帯の外の画素"));
    }
    if !matches!(gdi.bitmap(bitmap), Some(super::Bitmap::Device(device)) if device.pixels.get(cells.clone()).is_some()) {
        return Err(state("装置のビットマップか、その中の帯が無い"));
    }
    let Some(device) = gdi.device_mut(bitmap) else { return Ok(()) };
    for row in cells.step_by(stride) {
        let run = row.saturating_add(columns.start)..row.saturating_add(columns.end);
        if let Some(slots) = device.pixels.get_mut(run.clone()) {
            slots.fill(color);
        }
        device.paint_spare(run, top);
    }
    Ok(())
}

/// 転送元を使わない ROP で、論理の矩形を塗る。
///
/// # 契約
/// - 拒む: パターンを使う ROP で `pattern` が拒めば `End`。帯を読み書きできなければ `End`
/// - 後: clip と重なる部分が無いか、パターンを使う ROP で中空のブラシなら何もしない @test(sake::guests hollowfill::the_default_host_matches_windows)。あれば重なる矩形ごとに、各画素を ROP (パターン、転送元 0、転送先) の値にする
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の矩形を塗った後で止まる
/// - 順序: 重なる矩形を順に塗る
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Target, Area, Brush, u8) -> Result<(), End>)]
pub(super) fn fill(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, area: Area, brush: Brush, code: u8) -> Result<(), End> {
    let clipped = target.clip.intersect(area);
    if clipped.is_empty() {
        return Ok(());
    }
    if let (WHITENESS | BLACKNESS, Pixels::Device { bitmap, format: Format::Screen, .. }) = (code, &target.pixels) {
        // 転送元も転送先も模様も使わず、画素の 32 ビットの全てが 1 か 0 になる。
        let (color, top) = if code == WHITENESS { (device::WHITE, 0xFF) } else { (device::BLACK, 0) };
        for part in clipped.areas() {
            fill_color_device(ctx.dll_mut(), &target.pixels, *bitmap, *part, color, top)?;
        }
        return Ok(());
    }
    let pat = if uses_pattern(code) { pattern(ctx.dll(), api, brush, &target.pixels, &target.dc.attributes)? } else { Some(Pattern::Solid(0)) };
    let Some(pat) = pat else { return Ok(()) };
    if let (PATCOPY, Pattern::Solid(raw), Pixels::Device { bitmap, format: Format::Screen, .. }) = (code, &pat, &target.pixels) {
        // PATCOPY は転送先を参照しない。
        let [blue, green, red, top] = raw.to_le_bytes();
        let color = Rgb { red, green, blue };
        for part in clipped.areas() {
            fill_color_device(ctx.dll_mut(), &target.pixels, *bitmap, *part, color, top)?;
        }
        return Ok(());
    }
    for part in clipped.areas() {
        let pat = pat.laid(*part, Reading::of_rop3(code))?;
        paint(ctx, &target.pixels, *part, |x, y, old| Ok(rop3(code, pat.at(x, y), 0, old)))?;
    }
    Ok(())
}

/// 図形の中をブラシで塗る。ブラシは PatBlt ではなく DC の ROP2 で混ぜる (kikizake lines の random 系列で実機から測った規則)。
///
/// # 契約
/// - 前: `area` は装置の座標。右と下は含まない
/// - 拒む: 色表が空の 8 ビット以下の DIB、帯を読み書きできなければ `End`
/// - 後: 切り抜きの中の矩形をブラシと ROP2 で塗る
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の矩形を書いた後で止まる
fn fill_shape(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, area: Area, brush: Brush) -> Result<(), End> {
    let clipped = target.clip.intersect(area);
    if clipped.is_empty() {
        return Ok(());
    }
    let Some(pat) = pattern(ctx.dll(), api, brush, &target.pixels, &target.dc.attributes)? else { return Ok(()) };
    let mode = target.dc.attributes.rop2;
    for part in clipped.areas() {
        let pat = pat.laid(*part, Reading::of_rop2(mode))?;
        paint(ctx, &target.pixels, *part, |x, y, old| Ok(rop2(mode, pat.at(x, y), old)))?;
    }
    Ok(())
}

/// DC が選んでいるブラシ。
///
/// # 契約
/// - 拒む: DC のブラシが無ければ `End` (内部の不変条件の違反)
/// - 後: DC の選んでいるブラシ
/// - 失敗: 何も変えない
fn selected_brush(ctx: &Ctx<'_, '_, Gdi>, dc: &DcState) -> Result<Brush, End> {
    ctx.dll().brush_on(dc, dc.brush).ok_or(state("DC のブラシが無い"))
}

/// RECT を読んで 4 つの語にする。
///
/// # 契約
/// - 拒む: 読めない RECT は `End`
/// - 後: 左・上・右・下の並び
/// - 変える: ctx
/// - 失敗: 変えうる ctx — RECT を読むために借りる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32) -> Result<[i32; 4], End>)]
fn read_rect(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, rect: u32) -> Result<[i32; 4], End> {
    let bytes = abi::read_vec(ctx.core().process, ctx.env(), Va::new(rect), 16).or_unsupported(api, Gdi32Case::UnreadableRect)?;
    let word = |at: usize| bytes.get(at..at.saturating_add(4)).and_then(|part| part.try_into().ok()).map_or(0, i32::from_le_bytes);
    Ok([word(0), word(4), word(8), word(12)])
}

/// RECT を読んで左右・上下を正規化する。
///
/// # 契約
/// - 拒む: `read_rect` の拒むものは `End`
/// - 後: 左≦右・上≦下の並び
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `read_rect` に従う
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32) -> Result<[i32; 4], End>)]
fn read_rect_normalized(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, rect: u32) -> Result<[i32; 4], End> {
    let [mut left, mut top, mut right, mut bottom] = read_rect(ctx, api, rect)?;
    if right < left {
        std::mem::swap(&mut left, &mut right);
    }
    if bottom < top {
        std::mem::swap(&mut top, &mut bottom);
    }
    Ok([left, top, right, bottom])
}

/// 点の列の `index` 番目を論理の座標のまま読む。
///
/// # 契約
/// - 前: `points` に `index` 番目の点がある
/// - 拒む: 読めない点なら `End`
/// - 後: その点の論理の座標
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 点を読むために借りる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, u32) -> Result<[i32; 2], End>)]
fn read_logical_point(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, points: u32, index: u32) -> Result<[i32; 2], End> {
    let addr = points.checked_add(index.checked_mul(8).ok_or(state("点の場所"))?).ok_or(state("点の場所"))?;
    let bytes = abi::read_vec(ctx.core().process, ctx.env(), Va::new(addr), 8).or_unsupported(api, Gdi32Case::UnreadablePoint)?;
    let xb: [u8; 4] = bytes.get(0..4).and_then(|b| b.try_into().ok()).ok_or(state("点の並び"))?;
    let yb: [u8; 4] = bytes.get(4..8).and_then(|b| b.try_into().ok()).ok_or(state("点の並び"))?;
    Ok([i32::from_le_bytes(xb), i32::from_le_bytes(yb)])
}

/// 点の列 (x・y の対が count 個) を読んで装置の座標にする。
///
/// # 契約
/// - 前: `target` は選ばれた DC
/// - 拒む: 読めない点は `End`
/// - 後: 装置の座標の点の並び
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 点を読むために借りる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Target, u32, u32) -> Result<Vec<(i64, i64)>, End>)]
fn read_points(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, points: u32, count: u32) -> Result<Vec<(i64, i64)>, End> {
    let mut spots = Vec::new();
    for i in 0..count {
        let logical = read_logical_point(ctx, api, points, i)?;
        spots.push(target.dc.device(logical[0], logical[1]));
    }
    Ok(spots)
}


#[cfg(test)]
mod tests;
