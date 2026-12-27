//! ビットマップの模様のブラシ (gdi32 の `CreatePatternBrush`・`CreateDIBPatternBrush`・`CreateDIBPatternBrushPt`)。
//!
//! 全て Windows 実機 (guest/bmpmake.golden と guest/gdipat.golden) で測った。
//! - 模様は作ったときのビットマップの写しで、後でビットマップを変えても消しても変わらない。大きさはビットマップの大きさの
//!   まま (8x8 へ切らない) で、ブラシの原点から並べる。
//! - 白黒のビットマップの模様は、描くときの DC の文字の色 (ビット 0) と背景の色 (ビット 1) で塗る。32 ビットの画素は上の
//!   8 ビットまで写す。
//! - `CreateDIBPatternBrush` は GlobalLock して読み、GlobalUnlock する (最後のエラーの変わり方は GlobalUnlock のもの)。

use sake_save::Save;
use sake::win::args::{Hbitmap, Hglobal, Number};
use kome::Resource;

use super::family::Family;
use sake_gdi32_core::making::whitest;
use sake_gdi32_core::tile::{color_entries, table_len};
pub(super) use sake_gdi32_core::tile::{Axis, Reading, Run, Step, lead, pixel};
use super::api::{BI_RGB, DIB_RGB_COLORS, HEADER_LEN, header_extent, header_word};
use super::surface::{Depth, Layout, Quad, Rgb, from_raw, to_raw};
use super::{Bitmap, Brush, Device, Dib, Format, Gdi, Hgdi, Object, device};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use crate::cases::Gdi32Case;
use sake::win::ctx::Ctx;
use sake::win::{Reply, state};

/// 模様のブラシを作る関数。
pub static APIS: [Api; 3] = [
    api!(Gdi32, "CreatePatternBrush", portable create_pattern_brush),
    api!(Gdi32, "CreateDIBPatternBrush", create_dib_pattern_brush),
    api!(Gdi32, "CreateDIBPatternBrushPt", create_dib_pattern_brush_pt),
];

/// LOGBRUSH の形 BS_PATTERN と BS_DIBPATTERNPT。
const BS_PATTERN: u32 = 3;
const BS_DIBPATTERN: u32 = 5;
/// 色の表の使い方の、知らない値の始め (DIB_PAL_INDICES の 2 の次)。
const UNKNOWN_USAGE: u32 = 3;

/// 色の模様の画素 (上の行から)。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Painting {
    /// 32 ビットの値 (上の 8 ビット・赤・緑・青)。
    pub words: Vec<u32>,
    /// 網かけをせずに白黒のビットマップへ塗ると白になる画素 ([`white_of`])。
    pub whites: Vec<bool>,
}

/// 模様の画素 (上の行から)。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) enum Cells {
    /// 白黒: 真が背景の色、偽が文字の色。
    Mono(Vec<bool>),
    /// 色。
    Color(Painting),
}

/// ビットマップの模様。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Tile {
    /// 幅。
    pub width: u32,
    /// 高さ。
    pub height: u32,
    /// 画素 (幅 × 高さ)。
    pub cells: Cells,
    /// 元のビットマップの形式 (装置のビットマップは白黒が 1 ビット、色が 32 ビット)。
    pub depth: Depth,
    /// LOGBRUSH の形。
    pub style: u32,
}

impl Tile {
    /// 左上が文字の色で、背景の色と交互に並ぶ 2×2 の白黒の模様。
    pub(super) fn checker() -> Tile {
        Tile { width: 2, height: 2, cells: Cells::Mono(vec![false, true, true, false]), depth: Depth::Indexed1, style: BS_PATTERN }
    }
}

impl Tile {
    /// 装置のビットマップ `device` の模様。
    ///
    /// # 契約
    /// - 後: 白黒は白の画素が真、32 ビットは上の 8 ビットを含む値 @test(sake::guests bmpmake::the_default_host_matches_windows)
    fn of_device(device: &Device) -> Tile {
        let (depth, cells) = match device.format {
            Format::Mono => (Depth::Indexed1, Cells::Mono(device.pixels.iter().map(|pixel| *pixel == device::WHITE).collect())),
            Format::Screen => {
                let words = device.every_raw();
                let white = white_of(Depth::Rgb32, &[]);
                let whites = words.iter().map(|word| Some(*word) == white).collect();
                (Depth::Rgb32, Cells::Color(Painting { words, whites }))
            }
        };
        Tile { width: device.width, height: device.height, depth, cells, style: BS_PATTERN }
    }
}

/// 形式 `depth` の画素のうち、白黒のビットマップで白になる生の値。
///
/// # 契約
/// - 拒む: 色表の番号の形式で色表が空なら `None`
/// - 後: 色表の番号の形式は [`whitest`] の番号、直の色の形式は色に使わないビットが 0 の真っ白 @test(sake::guests dibdither::the_default_host_matches_windows)
fn white_of(depth: Depth, palette: &[Quad]) -> Option<u32> {
    if depth.masks().is_some() {
        return to_raw(device::WHITE, depth, &[]);
    }
    let mut table = Vec::with_capacity(palette.len());
    for quad in palette {
        table.push(quad.bytes());
    }
    if table.is_empty() { None } else { u32::try_from(whitest(&table)).ok() }
}

/// 並び `layout` の画素 `bytes` の、上の行からの画素。
///
/// # 契約
/// - 拒む: 画素が足りないか、色表の外の番号の画素があれば `None`
/// - 後: 幅 × 高さの画素。32 ビットの画素の値はそのまま (上の 8 ビットも)、他は色 (上の 8 ビットは 0)。白は [`white_of`] の値の画素 @test(sake::guests bmpmake::the_default_host_matches_windows)
fn cells_of(bytes: &[u8], layout: Layout, palette: &[Quad]) -> Option<Painting> {
    let band = layout.band(0..layout.height())?;
    let white = white_of(layout.depth(), palette);
    let count = host_len(layout.width().saturating_mul(layout.height()));
    let (mut words, mut whites) = (Vec::with_capacity(count), Vec::with_capacity(count));
    let mut row = Vec::new();
    for y in 0..layout.height() {
        band.read_row(bytes, y, 0..layout.width(), &mut row)?;
        for raw in &row {
            let cell = if layout.depth() == Depth::Rgb32 { *raw } else { to_raw(from_raw(*raw, layout.depth(), palette)?, Depth::Rgb32, &[])? };
            words.push(cell);
            whites.push(Some(*raw) == white);
        }
    }
    Some(Painting { words, whites })
}

impl Gdi {
    /// 模様のブラシを登録してハンドルを返す。
    ///
    /// # 契約
    /// - 拒む: オブジェクトが尽きれば `None` で何も変えない
    /// - 後: 模様をハンドルで引けるブラシ @test(sake::guests bmpmake::the_default_host_matches_windows)
    fn insert_tile(&mut self, tile: Tile) -> Option<Hgdi> {
        let coming = self.handles.coming(Family::Brush)?;
        let handle = self.insert(Object::Brush(Brush::Tile(coming)))?;
        self.tiles.insert(handle, tile);
        Some(handle)
    }

    /// ブラシ `handle` の模様。
    ///
    /// # 契約
    /// - 拒む: 模様のブラシでなければ `None`
    /// - 後: 作ったときの模様 @test(sake::guests bmpmake::the_default_host_matches_windows)
    pub(super) fn tile(&self, handle: Hgdi) -> Option<&Tile> {
        self.tiles.get(&handle)
    }
}

/// DIB セクション `dib` の画素の値を読む。
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Dib) -> Result<Painting, End>)]
fn section_cells(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dib: &Dib) -> Result<Painting, End> {
    let bytes = abi::read_vec(ctx.core().process, ctx.env(), dib.bits, host_len(dib.layout.bytes())).or_none()?.ok_or(state("DIB のメモリを読めない"))?;
    cells_of(&bytes, dib.layout, &dib.palette).ok_or(unsupported(api, Gdi32Case::PixelOutsideColorTable))
}

/// # 契約
/// - 拒む: 色表の外の番号の画素のある DIB セクションか、システムのカーソルの絵なら `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: ビットマップの今の画素を写した模様のブラシを作り、ハンドルを返す (DC に選んであるビットマップでも)。ビットマップでなければ NULL。最後のエラーは変えない @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 画素を読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hbitmap,)) -> Result<Reply, End>)]
fn create_pattern_brush(ctx: &mut Ctx<'_, '_, Gdi>, (bitmap,): (Hbitmap,)) -> Result<Reply, End> {
    const API: &str = "CreatePatternBrush";
    let found = ctx.dll().bitmap(Hgdi(bitmap.0)).cloned();
    let tile = match found {
        None => return Ok(Reply::Return(0)),
        Some(Bitmap::Artwork(_)) => return Err(unsupported(API, Gdi32Case::ArtworkPixels)),
        Some(Bitmap::Default) => Tile { width: 1, height: 1, cells: Cells::Mono(vec![false]), depth: Depth::Indexed1, style: BS_PATTERN },
        Some(Bitmap::Device(device)) => Tile::of_device(&device),
        Some(Bitmap::Dib(dib)) => Tile { width: dib.layout.width(), height: dib.layout.height(), cells: Cells::Color(section_cells(ctx, API, &dib)?), depth: dib.layout.depth(), style: BS_PATTERN },
    };
    let handle = ctx.dll_mut().insert_tile(tile).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// 詰めた DIB `packed` の模様のブラシを作る。
///
/// # 契約
/// - 拒む: DIB_PAL_COLORS と DIB_PAL_INDICES、読めない BITMAPINFO・画素、BITMAPINFOHEADER 以外の見出し、planes が 1 でない、知らないビット数、BI_RGB 以外の圧縮、作れない大きさ、2^ビット数を超える色の数、色表の外の番号の画素なら `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: NULL か、知らない `usage` なら NULL。他はビットマップの大きさのままの模様のブラシを作りハンドルを返す。最後のエラーは変えない @test(sake::guests bmpmake::the_default_host_matches_windows) @test(sake::guests gdipat::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 見出しと画素を読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, u32) -> Result<Reply, End>)]
fn packed_brush(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, packed: u32, usage: u32) -> Result<Reply, End> {
    if packed == 0 || usage >= UNKNOWN_USAGE {
        return Ok(Reply::Return(0));
    }
    if usage != DIB_RGB_COLORS {
        return Err(unsupported(api, Gdi32Case::DibPalColors));
    }
    let header = abi::read_vec(ctx.core().process, ctx.env(), Va::new(packed), HEADER_LEN).or_unsupported(api, Gdi32Case::UnreadableBitmapInfo)?;
    if header_word(&header, 0) != 40 {
        return Err(unsupported(api, Gdi32Case::OtherInfoHeader));
    }
    let [planes_low, planes_high, bits_low, bits_high] = header_word(&header, 12).to_le_bytes();
    if u16::from_le_bytes([planes_low, planes_high]) != 1 {
        return Err(unsupported(api, Gdi32Case::PlanesNotOne));
    }
    let depth = Depth::from_bits(u16::from_le_bytes([bits_low, bits_high])).ok_or(unsupported(api, Gdi32Case::OtherBitCount))?;
    if header_word(&header, 16) != BI_RGB {
        return Err(unsupported(api, Gdi32Case::OtherCompression));
    }
    let layout = Layout::new(header_extent(&header), depth).ok_or(unsupported(api, Gdi32Case::DibBadSize))?;
    let count = color_entries(depth, header_word(&header, 32)).ok_or(unsupported(api, Gdi32Case::PackedColorsUsed))?;
    let table = packed.checked_add(40).ok_or(unsupported(api, Gdi32Case::UnreadableBitmapInfo))?;
    let palette = color_table(ctx, api, table, count)?;
    let bits = table.checked_add(table_len(count)).ok_or(unsupported(api, Gdi32Case::UnreadablePixels))?;
    let bytes = abi::read_vec(ctx.core().process, ctx.env(), Va::new(bits), host_len(layout.bytes())).or_unsupported(api, Gdi32Case::UnreadablePixels)?;
    let cells = cells_of(&bytes, layout, &palette).ok_or(unsupported(api, Gdi32Case::PixelOutsideColorTable))?;
    let tile = Tile { width: layout.width(), height: layout.height(), cells: Cells::Color(cells), depth, style: BS_DIBPATTERN };
    let handle = ctx.dll_mut().insert_tile(tile).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// # 契約
/// - 拒む: [`packed_brush`] の拒むもの
/// - 後: 詰めた DIB の模様のブラシ ([`packed_brush`])。ブラシは写しなので元のメモリを消しても残る @test(sake::guests gdipat::the_default_host_matches_windows) @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 見出しと画素を読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Va, Number)) -> Result<Reply, End>)]
fn create_dib_pattern_brush_pt(ctx: &mut Ctx<'_, '_, Gdi>, (packed, usage): (Va, Number)) -> Result<Reply, End> {
    packed_brush(ctx, "CreateDIBPatternBrushPt", packed.get(), usage.0)
}

/// # 契約
/// - 拒む: kernel32 の GlobalLock と GlobalUnlock の拒む手、[`packed_brush`] の拒むもの
/// - 後: NULL なら NULL。他は GlobalLock した詰めた DIB の模様のブラシ ([`packed_brush`]) で、GlobalUnlock してから返す (鍵が残らなければ最後のエラーは 0、残れば変わらない) @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 鍵を足した後で止まる
/// - 順序: 鍵を足し、読んで作り、鍵を外す
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hglobal, Number)) -> Result<Reply, End>)]
fn create_dib_pattern_brush(ctx: &mut Ctx<'_, '_, Gdi>, (packed, usage): (Hglobal, Number)) -> Result<Reply, End> {
    const API: &str = "CreateDIBPatternBrush";
    if packed.0 == 0 {
        return Ok(Reply::Return(0));
    }
    let at = super::needs::lock_global(ctx, packed.0)?;
    let made = packed_brush(ctx, API, at, usage.0)?;
    super::needs::unlock_global(ctx, packed.0)?;
    Ok(made)
}

/// 見出しの後ろの番地 `table` に続く `count` 個の RGBQUAD の色表を読む。
///
/// # 契約
/// - 拒む: 色表を読めなければ `End`
/// - 後: 並びの順の色 @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, u32) -> Result<Vec<Quad>, End>)]
pub(super) fn color_table(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, table: u32, count: u32) -> Result<Vec<Quad>, End> {
    let bytes = abi::read_vec(ctx.core().process, ctx.env(), Va::new(table), host_len(table_len(count))).or_unsupported(api, Gdi32Case::UnreadableBitmapInfo)?;
    Ok(bytes.as_chunks::<4>().0.iter().map(|quad| Quad::from_bytes(*quad)).collect())
}

/// 白黒の模様の画素 `cells` を、文字の色 `text` と背景の色 `back` の色にする。
///
/// # 契約
/// - 後: 真は背景の色、偽は文字の色の、上の 8 ビットが 0 の値 @test(sake::guests bmpmake::the_default_host_matches_windows)
pub(super) fn painted(cells: &[bool], text: Rgb, back: Rgb) -> Vec<u32> {
    let word = |color: Rgb| u32::from_le_bytes([color.blue, color.green, color.red, 0]);
    cells.iter().map(|white| word(if *white { back } else { text })).collect()
}
