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
mod filled;
mod inks;
mod line;
mod pixel;
mod polygon;
mod raw;
mod rect;
mod region;
mod rows;
mod shape;
mod sink;
mod strip;
pub(crate) mod texts;
mod trace;

#[cfg(kani)]
mod proofs;

pub(super) use self::region::{fill_rgn, frame_rgn, invert_rgn, paint_rgn};
pub(super) use self::blend::{gdi_alpha_blend, gdi_transparent_blt};
pub use self::blend::{alpha_blend, over, transparent_blt};
pub(super) use self::blit::*;
pub use self::blit::fill_gradient;
pub use self::dib_blit::stretch_di_bits;
pub(super) use self::clip::*;
pub(super) use self::curve::*;
pub(super) use self::dib_blit::*;
pub(super) use self::filled::*;
pub(super) use self::line::*;
pub(super) use self::pixel::*;
pub(super) use self::polygon::*;
pub use self::raw::{Lent, Sheet, client_extent, lend, lend_unclipped, program_clip, put_raw_rows, raw_rows};
pub use self::clip::{ClassBrush, erase_background};
pub(super) use self::clip::{origin_bytes, written_origin};
use sake_num::{Absent, OrAbsent};
use sake_raster::geom::{Point, Size};
use crate::Narrowing;
use crate::windowed::Pane;
use crate::mapping::Lay;
use sake_raster::gdi::map::Bits;
use sake_raster::gdi::figure::Spot;
use sake_raster::gdi::plane::{Patch, Plane};
pub use self::pixel::draw_bitmap;
pub use self::strip::{Copied, Grain, Place, Share, Side, Stamp, copied_bitmap, edit_strip, holds_color, make_strip, mix_strip, stamp_strip, strip_pixels, strip_size, tint_strip};
#[cfg(kani)]
pub(super) use self::strip::mixed;
pub use self::rect::{draw_focus_rect, fill_rect, frame_rect, invert_rect};
pub(super) use self::shape::*;
pub(super) use self::trace::*;

use crate::colorref::ColorRef;
use crate::cases::Gdi32Case;
use sake::guest::Va;
use sake::win::ctx::Ctx;
use crate::Gdi;
use sake::win::abi::{self, Guest};
use super::api::dc_ref_of;
use sake_raster::gdi::{Rows, round, scan};
use super::dcattr::undrawable;
use super::regions::{COMPLEXREGION, Mode, NULLREGION, SIMPLEREGION, combine_scanline, complexity};
use super::entry::{hatch_raw, solid_raw};
use super::surface::{Area, Band, Depth, Held, Layout, Operands, Quad, Region, Rgb, SRCCOPY, from_raw, rop3, to_raw, uses_pattern, uses_source};
use super::tile::{self, Reading};
use self::inks::{Inks, tile_cells};
use self::sink::{Canvas, Sink, sink};
use self::pixel::Mix;
use super::{Bitmap, Brush, DcState, Dib, Format, Hgdi, Surface, device};
use sake::end::End;
use sake::guest::host_len;
use sake::win::api::{FALSE, TRUE, unsupported};
use sake::win::{Reply, state};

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
/// 上から下への行) か、装置のビットマップ (32 ビットの上から下への行として読み書きする) か、描いても何も残らない
/// 既定の 1x1 のビットマップ (並びは 1x1 の 32 ビット)。
pub(super) enum Pixels {
    Guest(Dib),
    Window { pane: Pane, layout: Layout },
    Device { bitmap: Hgdi, layout: Layout, format: Format },
    Nowhere { layout: Layout },
}

impl Pixels {
    /// DIB かウィンドウの面の並び。
    pub(super) const fn layout(&self) -> Layout {
        match self {
            Pixels::Guest(dib) => dib.layout,
            Pixels::Window { layout, .. } | Pixels::Device { layout, .. } | Pixels::Nowhere { layout } => *layout,
        }
    }

    /// DIB の色表 (ウィンドウの面は空)。
    pub(super) fn palette(&self) -> &[Quad] {
        match self {
            Pixels::Guest(dib) => &dib.palette,
            Pixels::Window { .. } | Pixels::Device { .. } | Pixels::Nowhere { .. } => &[],
        }
    }
}

/// 描く先: DC の状態、画素、面とシステムの領域と clip の重なり。
pub(super) struct Target {
    pub dc: DcState,
    pub pixels: Pixels,
    pub clip: Region,
}

impl Target {
    /// COLORREF の、この描く先での色。
    ///
    /// # 契約
    /// - 拒む: [`ColorRef::color`] の拒む COLORREF なら `End`
    /// - 後: DC の選ぶパレットと画素の色表で求めた色 @test(sake::guests palrgb::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    pub(super) fn color(&self, gdi: &Gdi, api: &'static str, color: ColorRef) -> Result<Rgb, End> {
        color.color(gdi.selected_palette(self.dc.palette)?, self.pixels.palette()).map_err(|outside| unsupported(api, Gdi32Case::from(outside)))
    }
}

/// DC と、その DC が描く画素。
pub(super) fn draw_target(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, handle: u32) -> Result<Target, End> {
    target_of(ctx, api, dc_ref_of(ctx.dll(), api, handle)?)
}

/// 状態 `current` の DC と、その DC が描く画素。
///
/// # 契約
/// - 拒む: [`undrawable`] の設定の DC、画面の DC なら `End`。DC のウィンドウが無いか面の大きさが無ければ `End` (内部の不変条件の違反)
/// - 後: DC の写し、描く画素 (DIB の写しかウィンドウと並び)、面の全体 (ウィンドウなら画面に入る所) をシステムの clip と DC の clip で切った領域。既定の 1x1 のビットマップを選んだ DC なら領域は空 @test(the_gdi_scenario_matches_windows) @test(sake::guests defdraw::the_default_host_matches_windows)
/// - 失敗: 何も変えない
fn target_of(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, current: &DcState) -> Result<Target, End> {
    if let Some(case) = undrawable(current) {
        return Err(unsupported(api, case));
    }
    let pixels = match current.surface {
        Surface::Bitmap(bitmap) => match ctx.dll().bitmap(bitmap) {
            Some(Bitmap::Device(device)) => device_pixels(bitmap, device)?,
            _ => match ctx.dll().dib_of(current) {
                Some(dib) => Pixels::Guest(dib.clone()),
                None => Pixels::Nowhere { layout: Layout::new(Size { width: 1, height: -1 }, Depth::Rgb32).ok_or(state("既定のビットマップの並び"))? },
            },
        },
        Surface::Screen => return Err(unsupported(api, Gdi32Case::DrawToScreenDc)),
        Surface::Window(hwnd) => Pixels::Window { pane: Pane::Client(hwnd), layout: ctx.dll().windows.layout(Pane::Client(hwnd)) },
        Surface::Frame(hwnd) => Pixels::Window { pane: Pane::Whole(hwnd), layout: ctx.dll().windows.layout(Pane::Whole(hwnd)) },
    };
    let bounds = match &pixels {
        Pixels::Window { pane, .. } => ctx.dll().windows.area(*pane),
        // 既定のビットマップへ描く関数は成功し、画素は変わらない (guest/defdraw.golden)。
        Pixels::Nowhere { .. } => Area { left: 0, top: 0, right: 0, bottom: 0 },
        Pixels::Guest(_) | Pixels::Device { .. } => pixels.layout().bounds(),
    };
    let clip = clipped(ctx.dll(), current, bounds);
    Ok(Target { dc: current.bare(), pixels, clip })
}

/// [`draw_target`] の、DC にプログラムが選んでいる切り抜きでは切らないもの。
///
/// # 契約
/// - 拒む: [`draw_target`] の拒む DC なら `End`
/// - 後: DC の切り抜きを外した [`draw_target`] の答え @test(sake::guests gdipvis::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも
pub(super) fn unclipped_target(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, handle: u32) -> Result<Target, End> {
    let mut current = dc_ref_of(ctx.dll(), api, handle)?.clone();
    current.clip = None;
    target_of(ctx, api, &current)
}

/// 転送元の DC と、その DC から読む画素。
///
/// # 契約
/// - 拒む: [`draw_target`] の拒む DC、既定の 1x1 のビットマップを選んだ DC、ウィンドウの全体の DC なら `End`
/// - 後: [`draw_target`] の答え
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (`draw_target` が確かめる)
#[flux_rs::spec(fn(&Ctx<Gdi>, &str, u32) -> Result<Target, End>)]
pub(super) fn source_target(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, handle: u32) -> Result<Target, End> {
    let source = draw_target(ctx, api, handle)?;
    match source.pixels {
        Pixels::Nowhere { .. } => Err(unsupported(api, Gdi32Case::DefaultMonoBitmapSource)),
        Pixels::Window { pane: Pane::Whole(_), .. } => Err(unsupported(api, Gdi32Case::WholeWindowRead)),
        Pixels::Guest(_) | Pixels::Window { .. } | Pixels::Device { .. } => Ok(source),
    }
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
    let layout = Layout::new(Size { width: device.width.cast_signed(), height }, Depth::Rgb32).ok_or(state("装置のビットマップの並び"))?;
    Ok(Pixels::Device { bitmap, layout, format: device.format })
}

/// 面の全体 `bounds` を DC のシステムの clip、ウィンドウの描ける所、clip で切った領域。
///
/// # 契約
/// - 後: `bounds` とシステムの clip、追う DC ならウィンドウの描ける所、DC の clip (在るもの) の重なり @test(the_gdi_scenario_matches_windows) @test(sake::guests dcclip::the_default_host_matches_windows)
fn clipped(gdi: &Gdi, dc: &DcState, bounds: Area) -> Region {
    let mut clip = Region::rect(bounds);
    let seen = match (dc.narrowing, dc.surface) {
        (Narrowing::Follows, Surface::Window(hwnd)) => gdi.windows.seen(hwnd),
        (Narrowing::Follows | Narrowing::Fixed, _) => None,
    };
    for limit in dc.system.iter().chain(seen).chain(dc.clip.as_ref().map(Held::points)) {
        clip = clip.intersect_region(limit);
    }
    clip
}

/// クリップを保存・照会するときは、切った後でつながる帯を一つにする。
/// 描画だけなら帯をつなぎ直す必要はない。
fn clip_to_rect(region: &Region, rect: Area) -> Region {
    if region.areas().len() <= 1 {
        region.intersect(rect)
    } else {
        combine_scanline(region.areas(), &[rect], Mode::And)
    }
}

/// 面の大きさ。描画はできなくても読める (既定の 1x1 のビットマップでも)。
fn surface_bounds(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, current: &DcState) -> Result<Area, End> {
    let bounds = match current.surface {
        Surface::Bitmap(bitmap) => match ctx.dll().bitmap(bitmap) {
            Some(Bitmap::Device(device)) => Area { left: 0, top: 0, right: i64::from(device.width), bottom: i64::from(device.height) },
            Some(Bitmap::Dib(_)) => ctx.dll().dib_of(current).ok_or(state("DIB の面"))?.layout.bounds(),
            _ => Area { left: 0, top: 0, right: 1, bottom: 1 },
        },
        Surface::Screen => return Err(unsupported(api, Gdi32Case::ScreenDc)),
        Surface::Window(hwnd) => ctx.dll().windows.area(Pane::Client(hwnd)),
        Surface::Frame(hwnd) => ctx.dll().windows.area(Pane::Whole(hwnd)),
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
fn device_point(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, handle: u32, x: u32, y: u32) -> Result<Option<(Hgdi, Option<usize>)>, End> {
    let Some(dc) = ctx.dll().dc_ref(Hgdi(handle)).filter(|dc| undrawable(dc).is_none()) else { return Ok(None) };
    let Some(bitmap) = dc.bitmap() else { return Ok(None) };
    let Some(Bitmap::Device(device)) = ctx.dll().bitmap(bitmap) else { return Ok(None) };
    let bounds = Area::at(Point { x: 0, y: 0 }, Size { width: i64::from(device.width), height: i64::from(device.height) });
    let Point { x: left, y: top } = dc.shift(api)?.point(x.cast_signed(), y.cast_signed());
    if !clipped(ctx.dll(), dc, bounds).contains(Point { x: left, y: top }) {
        return Ok(Some((bitmap, None)));
    }
    let index = top.checked_mul(i64::from(device.width)).and_then(|row| row.checked_add(left)).and_then(|index| usize::try_from(index).ok());
    Ok(Some((bitmap, index)))
}

/// ROP の値の三項の番号。
const fn rop_code(rop: u32) -> u8 {
    let [_, _, code, _] = rop.to_le_bytes();
    code
}

/// 論理の点と大きさの装置の矩形。負の幅・高さは、点の反対の側に同じ大きさの矩形を取る (guest/patworld.golden)。
fn area(api: &'static str, dc: &DcState, x: u32, y: u32, width: u32, height: u32) -> Result<Area, End> {
    let (width, height) = (i64::from(width.cast_signed()), i64::from(height.cast_signed()));
    let Point { x: left, y: top } = dc.shift(api)?.point(x.cast_signed(), y.cast_signed());
    Ok(Area::at(Point { x: left.saturating_add(width.min(0)), y: top.saturating_add(height.min(0)) }, Size { width: width.saturating_abs(), height: height.saturating_abs() }))
}

/// 点を写すだけで写像の下でも描ける描画。
enum Drawn<'a> {
    /// LineTo の一本の線。
    Line(&'a self::line::PenDraw),
    /// Rectangle の枠と中。
    Frame(&'a self::line::PenDraw),
}

/// 描くものの点の写し方。
///
/// # 契約
/// - 拒む: 世界の変換が回転か傾けを持つ、線が世界の変換の下にある、伸縮のある写像の太いペンや x を 3/2 倍以上に伸ばす幅 1 の
///   ペンの線は `Unsupported`
/// - 後: 平行移動だけならそのずれ、他は点ごとの写像 @test(sake::guests mapdraw::the_default_host_matches_windows)
fn lay(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, drawn: Drawn<'_>) -> Result<Lay, End> {
    let map = target.dc.place().map();
    if map.shift().is_some() {
        return Ok(Lay::Shift(target.dc.shift(api)?));
    }
    let points = map.upright()
        && match drawn {
            Drawn::Line(pen) => !map.worldly() && pen.cosmetic() && !(pen.width == 1 && !pen.null() && map.stretches_across()),
            Drawn::Frame(pen) => pen.cosmetic(),
        };
    if !points {
        return Err(unsupported(api, Gdi32Case::MappedDrawing));
    }
    let mut settled = *map;
    settled.settle();
    Ok(Lay::Mapped(settled, super::mapping::bits(ctx)))
}

/// PatBlt が塗る画素のうち、`target` の clip に入るもの ([`Patch`])。
fn patch(target: &Target, bits: Bits, at: Point<i32>, size: Size<i32>) -> Region {
    match Patch::of(target.dc.place().map(), bits, at, size) {
        Patch::Upright(area) => target.clip.intersect(area),
        Patch::Slanted(corners) => target.clip.intersect_region(&Region::of_rows(&scan::polygon_rows(&[corners], false, 0..i64::from(target.pixels.layout().height())))),
    }
}

/// ブラシの模様: 一色か、白黒のビットマップへの単色のブラシの 8x8 の白黒か、
/// 網かけのブラシ (8 ごとの並び。ブラシの原点だけずれる)。
#[derive(Clone)]
enum Pattern {
    Solid(u32),
    Dither(Box<[u32; 64]>),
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
    fn laid(&self, area: Area, reading: Reading) -> Result<Laid<'_>, End> {
        let left = u32::try_from(area.left).map_err(|_| state("面の外の画素"))?;
        let lead = match self {
            Pattern::Tile { size: [width, _], origin: [from, _], depth, .. } => {
                // 8 ビットより浅い面では、混ぜ方によらず一つの読み方になる (guest/patshape.golden の indexed4)。
                let reading = if depth.bits() < 8 { Reading::Mixed } else { reading };
                tile::lead(left, *from, *width, cell_step(*depth), reading)
            }
            Pattern::Solid(_) | Pattern::Dither(_) | Pattern::Hatch { .. } => 0,
        };
        Ok(Laid { pattern: self, left, lead })
    }
}

impl Laid<'_> {
    /// # 契約
    /// - 後: 装置の座標 (`x`, `y`) の画素の模様の値 @test(sake::guests patphase::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    fn at(&self, x: u32, y: u32) -> u32 {
        match self.pattern {
            Pattern::Solid(value) => *value,
            // 装置の座標に据えつけで、ブラシの原点は効かない。
            Pattern::Dither(cells) => cells.get(host_len((y % 8).wrapping_mul(8).wrapping_add(x % 8))).copied().absent(Absent::PastEnd, 0),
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
                tile::pixel(cells.get(row..).absent_default(Absent::PastEnd), at, *width, step)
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
fn cell_step(depth: Depth) -> u32 {
    u32::from(depth.bits() / 8).max(1)
}

/// ブラシの色の、DIB の形式での模様。中空のブラシなら `None` (何も描かない。Windows 実機 guest/hollowfill.golden)。
fn pattern(gdi: &Gdi, api: &'static str, brush: Brush, target: &Target) -> Result<Option<Pattern>, End> {
    let attributes = &target.dc.attributes;
    let inks = Inks::of(&target.pixels);
    let raw = |color: Rgb| to_raw(color, Depth::Rgb32, &[]).ok_or(state("32 ビットの色"));
    let empty = unsupported(api, Gdi32Case::DibEmptyColorTable);
    Ok(Some(match brush {
        Brush::Solid(color) => {
            let color = target.color(gdi, api, color)?;
            if inks.mono {
                let mut cells = Box::new([0; 64]);
                for (cell, shade) in cells.iter_mut().zip(device::mono_brush(color)) {
                    *cell = raw(shade)?;
                }
                Pattern::Dither(cells)
            } else {
                Pattern::Solid(solid_raw(color, inks.depth, inks.palette).ok_or(empty)?)
            }
        }
        Brush::Hollow => return Ok(None),
        Brush::Hatch(color, style) => {
            // 実機 (guest/gdihatch.golden): TRANSPARENT でも PatBlt では背景を塗る。
            let back = target.color(gdi, api, attributes.background)?;
            let [fore, back] = hatch_raw(target.color(gdi, api, color)?, back, inks.depth, inks.palette).ok_or(empty)?;
            Pattern::Hatch { fore: inks.stored(fore), back: inks.stored(back), style, origin: attributes.brush_origin.used() }
        }
        Brush::Tile(handle) => {
            let tile = gdi.tile(handle).ok_or(state("ブラシの模様が無い"))?;
            Pattern::Tile { cells: tile_cells(gdi, api, tile, &inks, target)?, size: [tile.width, tile.height], origin: attributes.brush_origin.used(), depth: inks.depth }
        }
    }))
}

/// 矩形 `area` (面の中) を含む行の帯。
/// 一行だけの矩形なら、その列だけの帯 (SetPixel・GetPixel が行の全体を読み書きしない)。
fn band_of(pixels: &Pixels, area: Area) -> Result<Band, End> {
    let row = |value: i64| u32::try_from(value).map_err(|_| state("面の外の行"));
    let (top, bottom) = (row(area.top)?, row(area.bottom)?);
    let layout = pixels.layout();
    let band = if top.checked_add(1) == Some(bottom) { layout.span(top, row(area.left)?..row(area.right)?) } else { layout.band(top..bottom) };
    band.ok_or(state("面の外の行"))
}

/// 帯を読む。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Pixels, Band) -> Result<Vec<u8>, End>)]
fn read_target_band(ctx: &mut Ctx<'_, '_, Gdi>, pixels: &Pixels, band: Band) -> Result<Vec<u8>, End> {
    match pixels {
        Pixels::Guest(dib) => {
            let at = dib.bits.get().checked_add(band.offset).ok_or(state("DIB の位置"))?;
            abi::read_vec(ctx.core().process, ctx.env(), Va::new(at), host_len(band.len)).or_none()?.ok_or(state("DIB のメモリを読めない"))
        }
        Pixels::Window { pane, .. } => {
            ctx.dll_mut().windows.pixels_in(*pane, band_range(band)?).ok_or(state("DC のウィンドウが無い"))
        }
        Pixels::Device { bitmap, .. } => {
            let Some(Bitmap::Device(device)) = ctx.dll().bitmap(*bitmap) else { return Err(state("装置のビットマップが無い")) };
            let range = band_range(band)?;
            let mut bytes = Vec::with_capacity(range.len());
            let mut raws = Vec::with_capacity(range.len() / 4);
            device.raws(range.start / 4..range.end / 4, &mut raws).ok_or(state("装置のビットマップの外の帯"))?;
            bytes.extend(raws.iter().flat_map(|raw| raw.to_le_bytes()));
            Ok(bytes)
        }
        Pixels::Nowhere { .. } => Err(state("既定のビットマップの帯の読み込み")),
    }
}

/// 帯の面の中のバイトの範囲。
fn band_range(band: Band) -> Result<core::ops::Range<usize>, End> {
    let start = host_len(band.offset);
    Ok(start..start.checked_add(host_len(band.len)).ok_or(state("帯の長さ"))?)
}

/// 帯を書き戻す。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Pixels, Band, &[u8]) -> Result<(), End>)]
fn write_band(ctx: &mut Ctx<'_, '_, Gdi>, pixels: &Pixels, band: Band, bytes: &[u8]) -> Result<(), End> {
    match pixels {
        Pixels::Guest(dib) => {
            let at = dib.bits.get().checked_add(band.offset).ok_or(state("DIB の位置"))?;
            if abi::write_bytes(ctx.core().process, ctx.env(), Va::new(at), bytes).or_none()?.is_some() { Ok(()) } else { Err(state("DIB のメモリへ書けない")) }
        }
        Pixels::Window { pane, .. } => {
            let range = band_range(band)?;
            if range.len() != bytes.len() {
                return Err(state("帯と画素の長さが違う"));
            }
            ctx.dll_mut().windows.write(*pane, range.start, bytes).ok_or(state("DC のウィンドウが無いか、面の外の帯"))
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
        Pixels::Nowhere { .. } => Err(state("既定のビットマップの帯への書き込み")),
    }
}

/// 面の中の空でない矩形 `area` の各画素を `pixel(x, y, 転送先)` の値にする。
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
        band.write_row(&mut bytes, Point { x: left, y }, &row).ok_or(state("帯の外の画素"))?;
    }
    write_band(ctx, pixels, band, &bytes)
}

/// ホストが持つカラー装置ビットマップの矩形を一色にする。`top` は塗った後の上の 8 ビット。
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
    fill_region(ctx, api, target, &target.clip.intersect(area), brush, code)
}

/// clip の中の領域 `clipped` を、選んだブラシ `brush` と ROP の番号 `code` で塗る。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Target, &Region, Brush, u8) -> Result<(), End>)]
fn fill_region(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, clipped: &Region, brush: Brush, code: u8) -> Result<(), End> {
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
    let pat = if uses_pattern(code) { pattern(ctx.dll(), api, brush, target)? } else { Some(Pattern::Solid(0)) };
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
        paint(ctx, &target.pixels, *part, |x, y, old| Ok(rop3(code, Operands { pattern: pat.at(x, y), source: 0, destination: old })))?;
    }
    Ok(())
}

/// 図形の中をブラシで塗る。ブラシは PatBlt ではなく DC の ROP2 で混ぜる (kikizake lines の random 系列で実機から測った規則)。
fn fill_shape(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, area: Area, brush: Brush) -> Result<(), End> {
    let clipped = target.clip.intersect(area);
    if clipped.is_empty() {
        return Ok(());
    }
    let Some(pat) = pattern(ctx.dll(), api, brush, target)? else { return Ok(()) };
    let mode = target.dc.attributes.rop2;
    for part in clipped.areas() {
        let pat = pat.laid(*part, Reading::of_rop2(mode))?;
        paint(ctx, &target.pixels, *part, |x, y, old| Ok(rop2(mode, pat.at(x, y), old)))?;
    }
    Ok(())
}

/// DC が選んでいるブラシ。
fn selected_brush(ctx: &Ctx<'_, '_, Gdi>, dc: &DcState) -> Result<Brush, End> {
    ctx.dll().brush_on(dc, dc.brush).ok_or(state("DC のブラシが無い"))
}

/// RECT を読んで 4 つの語にする。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32) -> Result<[i32; 4], End>)]
fn read_rect(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, rect: u32) -> Result<[i32; 4], End> {
    let bytes = abi::read_vec(ctx.core().process, ctx.env(), Va::new(rect), 16).or_unsupported(api, Gdi32Case::UnreadableRect)?;
    let mut words = [0; 4];
    for (slot, part) in words.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *slot = i32::from_le_bytes(*part);
    }
    Ok(words)
}

/// RECT を 4 語目 (+0xc) から読む。FrameRect・InvertRect・CreateRectRgnIndirect はこの順で読むので、読めない RECT は
/// +0xc の語が最初に届く不通の番地の access violation になる (guest/gdibadptr.golden の framer・invertr・crri)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: [左, 上, 右, 下]。読めなければ呼び出したスレッドの access violation の答え @test(sake::guests gdibadptr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 例外を起こす途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, Va) -> Result<Result<[i32; 4], Reply>, End>)]
pub(crate) fn read_rect_bottom_first(ctx: &mut Ctx<'_, '_, Gdi>, rect: Va) -> Result<Result<[i32; 4], Reply>, End> {
    let bottom = match ctx.read_or_raise::<[u8; 4]>(rect.wrapping_add(12))? {
        Ok(bytes) => i32::from_le_bytes(bytes),
        Err(reply) => return Ok(Err(reply)),
    };
    Ok(ctx.read_or_raise::<[u8; 12]>(rect)?.map(|bytes| [0, 4, 8].map(|at| sake::win::api::le_i32_at(&bytes, at / 4))).map(|[left, top, right]| [left, top, right, bottom]))
}

/// RECT を読んで左右・上下を正規化する。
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
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, u32) -> Result<[i32; 2], End>)]
fn read_logical_point(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, points: u32, index: u32) -> Result<[i32; 2], End> {
    readable_point(ctx, points, index)?.ok_or(unsupported(api, Gdi32Case::UnreadablePoint))
}

/// 点の列の `index` 番目を論理の座標のまま読む。読めなければ `None`。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32, u32) -> Result<Option<[i32; 2]>, End>)]
fn readable_point(ctx: &mut Ctx<'_, '_, Gdi>, points: u32, index: u32) -> Result<Option<[i32; 2]>, End> {
    let addr = points.checked_add(index.checked_mul(8).ok_or(state("点の場所"))?).ok_or(state("点の場所"))?;
    let Ok(bytes) = abi::read_vec(ctx.core().process, ctx.env(), Va::new(addr), 8) else { return Ok(None) };
    let xb: [u8; 4] = bytes.get(0..4).and_then(|b| b.try_into().ok()).ok_or(state("点の並び"))?;
    let yb: [u8; 4] = bytes.get(4..8).and_then(|b| b.try_into().ok()).ok_or(state("点の並び"))?;
    Ok(Some([i32::from_le_bytes(xb), i32::from_le_bytes(yb)]))
}

/// 点の列 (x・y の対が count 個) を読んで 28.4 の装置の座標にする。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Plane, u32, u32) -> Result<Vec<Spot>, End>)]
fn read_points(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, plane: &Plane, points: u32, count: u32) -> Result<Vec<Spot>, End> {
    read_readable_points(ctx, plane, points, count)?.ok_or(unsupported(api, Gdi32Case::UnreadablePoint))
}

/// [`read_points`] と同じく読む。読めない点があれば `None` (Polygon と PolylineTo はエラーを変えずに FALSE にする。
/// guest/gdibadptr.golden の poly・plto)。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Plane, u32, u32) -> Result<Option<Vec<Spot>>, End>)]
fn read_readable_points(ctx: &mut Ctx<'_, '_, Gdi>, plane: &Plane, points: u32, count: u32) -> Result<Option<Vec<Spot>>, End> {
    let logical = logical_points(ctx, points, count)?;
    Ok(logical.map(|points| points.into_iter().map(|(x, y)| plane.spot(Point { x, y })).collect()))
}

/// 点の列を論理の座標のまま読む。読めない点があれば `None`。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32, u32) -> Result<Option<Vec<(i32, i32)>>, End>)]
fn logical_points(ctx: &mut Ctx<'_, '_, Gdi>, points: u32, count: u32) -> Result<Option<Vec<(i32, i32)>>, End> {
    let mut found = Vec::new();
    for i in 0..count {
        let Some([x, y]) = readable_point(ctx, points, i)? else { return Ok(None) };
        found.push((x, y));
    }
    Ok(Some(found))
}

#[cfg(test)]
mod tests;
