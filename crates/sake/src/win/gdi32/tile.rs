//! ビットマップの模様のブラシ (gdi32 の `CreatePatternBrush`・`CreateDIBPatternBrush`・`CreateDIBPatternBrushPt`)。
//!
//! 全て Windows 実機 (guest/bmpmake.golden と guest/gdipat.golden) で測った。
//! - 模様は作ったときのビットマップの写しで、後でビットマップを変えても消しても変わらない。大きさはビットマップの大きさの
//!   まま (8x8 へ切らない) で、ブラシの原点から並べる。
//! - 白黒のビットマップの模様は、描くときの DC の文字の色 (ビット 0) と背景の色 (ビット 1) で塗る。32 ビットの画素は上の
//!   8 ビットまで写す。
//! - `CreateDIBPatternBrush` は GlobalLock して読み、GlobalUnlock する (最後のエラーの変わり方は GlobalUnlock のもの)。

use kome::Resource;

use super::family::Family;
use super::api::{BI_RGB, DIB_RGB_COLORS, HEADER_LEN, header_word};
use super::surface::{Depth, Layout, Quad, Rgb, from_raw, to_raw};
use super::{Bitmap, Brush, Device, Dib, Format, Gdi, Hgdi, Object, device};
use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Gdi32Case;
use crate::win::ctx::Ctx;
use crate::win::{Reply, state};

/// 模様のブラシを作る関数。
pub static APIS: [Api; 3] = [
    api!(Gdi32, "CreatePatternBrush", create_pattern_brush),
    api!(Gdi32, "CreateDIBPatternBrush", create_dib_pattern_brush),
    api!(Gdi32, "CreateDIBPatternBrushPt", create_dib_pattern_brush_pt),
];

/// LOGBRUSH の形 BS_PATTERN と BS_DIBPATTERNPT。
const BS_PATTERN: u32 = 3;
const BS_DIBPATTERN: u32 = 5;
/// 色の表の使い方の、知らない値の始め (DIB_PAL_INDICES の 2 の次)。
const UNKNOWN_USAGE: u32 = 3;

/// 色の模様の画素 (上の行から)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Painting {
    /// 32 ビットの値 (上の 8 ビット・赤・緑・青)。
    pub words: Vec<u32>,
    /// 網かけをせずに白黒のビットマップへ塗ると白になる画素 ([`white_of`])。
    pub whites: Vec<bool>,
}

/// 模様の画素 (上の行から)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Cells {
    /// 白黒: 真が背景の色、偽が文字の色。
    Mono(Vec<bool>),
    /// 色。
    Color(Painting),
}

/// ビットマップの模様。
#[derive(Clone, Debug, PartialEq, Eq)]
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
    /// 装置のビットマップ `device` の模様。
    ///
    /// # 契約
    /// - 後: 白黒は白の画素が真、32 ビットは上の 8 ビットを含む値 @test(sake::guests bmpmake::the_default_host_matches_windows)
    /// - 変える: なし
    fn of_device(device: &Device) -> Tile {
        let (depth, cells) = match device.format {
            Format::Mono => (Depth::Indexed1, Cells::Mono(device.pixels.iter().map(|pixel| *pixel == device::WHITE).collect())),
            Format::Screen => {
                let mut words = Vec::with_capacity(device.pixels.len());
                for (index, color) in device.pixels.iter().enumerate() {
                    words.push(u32::from_le_bytes([color.blue, color.green, color.red, device.spare_of(index)]));
                }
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
/// - 後: 色表の番号の形式は [`super::making::whitest`] の番号、直の色の形式は色に使わないビットが 0 の真っ白 @test(sake::guests dibdither::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(Depth, &[Quad]) -> Option<u32>)]
fn white_of(depth: Depth, palette: &[Quad]) -> Option<u32> {
    if depth.masks().is_some() {
        return to_raw(device::WHITE, depth, &[]);
    }
    let mut table = Vec::with_capacity(palette.len());
    for quad in palette {
        table.push(quad.bytes());
    }
    if table.is_empty() { None } else { u32::try_from(super::making::whitest(&table)).ok() }
}

/// 並び `layout` の画素 `bytes` の、上の行からの画素。
///
/// # 契約
/// - 拒む: 画素が足りないか、色表の外の番号の画素があれば `None`
/// - 後: 幅 × 高さの画素。32 ビットの画素の値はそのまま (上の 8 ビットも)、他は色 (上の 8 ビットは 0)。白は [`white_of`] の値の画素 @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 切れ端はどの長さでも (足りなければ断る)
#[flux_rs::spec(fn(&[u8], Layout, &[Quad]) -> Option<Painting>)]
fn cells_of(bytes: &[u8], layout: Layout, palette: &[Quad]) -> Option<Painting> {
    let band = layout.band(0, layout.height())?;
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
    /// - 変える: self.handles, self.objects, self.tiles
    /// - 失敗: 何も変えない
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
    /// - 変える: なし
    pub(super) fn tile(&self, handle: Hgdi) -> Option<&Tile> {
        self.tiles.get(&handle)
    }
}

/// DIB セクション `dib` の画素の値を読む。
///
/// # 契約
/// - 拒む: 画素を読めないか、色表の外の番号の画素があれば `End`
/// - 後: [`cells_of`] の値
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 画素の値はどれでも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Dib) -> Result<Painting, End>)]
fn section_cells(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dib: &Dib) -> Result<Painting, End> {
    let bytes = abi::read_vec(ctx.core().process, ctx.env(), dib.bits, host_len(dib.layout.bytes())).or_none()?.ok_or(state("DIB のメモリを読めない"))?;
    cells_of(&bytes, dib.layout, &dib.palette).ok_or(unsupported(api, Gdi32Case::PixelOutsideColorTable))
}

/// # 契約
/// - 拒む: 色表の外の番号の画素のある DIB セクションか、システムのカーソルの絵なら `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: ビットマップの今の画素を写した模様のブラシを作り、ハンドルを返す (DC に選んであるビットマップでも)。ビットマップでなければ NULL。最後のエラーは変えない @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn create_pattern_brush(ctx: &mut Ctx<'_, '_, Gdi>, (bitmap,): (u32,)) -> Result<Reply, End> {
    const API: &str = "CreatePatternBrush";
    let found = ctx.dll().bitmap(Hgdi(bitmap)).cloned();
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 見出しと画素を読むために借りる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読むだけ)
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
    let layout = Layout::new(header_word(&header, 4).cast_signed(), header_word(&header, 8).cast_signed(), depth).ok_or(unsupported(api, Gdi32Case::DibBadSize))?;
    let count = match depth {
        Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8 => {
            let used = header_word(&header, 32);
            let full = 1u32 << depth.bits();
            if used > full {
                return Err(unsupported(api, Gdi32Case::PackedColorsUsed));
            }
            if used == 0 { full } else { used }
        }
        Depth::Rgb555 | Depth::Rgb565 | Depth::Rgb24 | Depth::Rgb32 => 0,
    };
    let table = packed.checked_add(40).ok_or(unsupported(api, Gdi32Case::UnreadableBitmapInfo))?;
    let palette = color_table(ctx, api, table, count)?;
    let bits = table.checked_add(count.saturating_mul(4)).ok_or(unsupported(api, Gdi32Case::UnreadablePixels))?;
    let bytes = abi::read_vec(ctx.core().process, ctx.env(), Va::new(bits), host_len(layout.bytes())).or_unsupported(api, Gdi32Case::UnreadablePixels)?;
    let cells = cells_of(&bytes, layout, &palette).ok_or(unsupported(api, Gdi32Case::PixelOutsideColorTable))?;
    let tile = Tile { width: layout.width(), height: layout.height(), cells: Cells::Color(cells), depth, style: BS_DIBPATTERN };
    let handle = ctx.dll_mut().insert_tile(tile).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// # 契約
/// - 拒む: [`packed_brush`] の拒むもの
/// - 後: 詰めた DIB の模様のブラシ ([`packed_brush`])。ブラシは写しなので元のメモリを消しても残る @test(sake::guests gdipat::the_default_host_matches_windows) @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 見出しと画素を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
fn create_dib_pattern_brush_pt(ctx: &mut Ctx<'_, '_, Gdi>, (packed, usage): (u32, u32)) -> Result<Reply, End> {
    packed_brush(ctx, "CreateDIBPatternBrushPt", packed, usage)
}

/// # 契約
/// - 拒む: kernel32 の GlobalLock と GlobalUnlock の拒む手、[`packed_brush`] の拒むもの
/// - 後: NULL なら NULL。他は GlobalLock した詰めた DIB の模様のブラシ ([`packed_brush`]) で、GlobalUnlock してから返す (鍵が残らなければ最後のエラーは 0、残れば変わらない) @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 鍵を足した後で止まる
/// - 順序: 鍵を足し、読んで作り、鍵を外す
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
fn create_dib_pattern_brush(ctx: &mut Ctx<'_, '_, Gdi>, (packed, usage): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "CreateDIBPatternBrush";
    if packed == 0 {
        return Ok(Reply::Return(0));
    }
    let at = super::needs::lock_global(ctx, packed)?;
    let made = packed_brush(ctx, API, at, usage)?;
    super::needs::unlock_global(ctx, packed)?;
    Ok(made)
}

/// 見出しの後ろの番地 `table` に続く `count` 個の RGBQUAD の色表を読む。
///
/// # 契約
/// - 拒む: 色表を読めなければ `End`
/// - 後: 並びの順の色 @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地と数はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, u32) -> Result<Vec<Quad>, End>)]
pub(super) fn color_table(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, table: u32, count: u32) -> Result<Vec<Quad>, End> {
    let bytes = abi::read_vec(ctx.core().process, ctx.env(), Va::new(table), host_len(count.saturating_mul(4))).or_unsupported(api, Gdi32Case::UnreadableBitmapInfo)?;
    Ok(bytes.as_chunks::<4>().0.iter().map(|quad| Quad::from_bytes(*quad)).collect())
}

/// 装置の座標 `at` の、原点 `origin` から大きさ `size` で並べた模様の中の位置。
///
/// # 契約
/// - 前: `size` は 0 でない
/// - 後: 原点からの差を大きさで割った、0 以上で大きさより小さい余り (大きさが 0 なら 0) @kani(gdi_tile_wrap) @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 位置と原点はどの値でも (証明 gdi_tile_wrap が全ての値を確かめる)
#[flux_rs::spec(fn(u32, i32, u32) -> u32)]
pub(super) fn wrap(at: u32, origin: i32, size: u32) -> u32 {
    let inside = i64::from(at).saturating_sub(i64::from(origin)).checked_rem_euclid(i64::from(size)).unwrap_or(0);
    let [a, b, c, d, ..] = inside.to_le_bytes();
    u32::from_le_bytes([a, b, c, d])
}

/// 白黒の模様の画素 `cells` を、文字の色 `text` と背景の色 `back` の色にする。
///
/// # 契約
/// - 後: 真は背景の色、偽は文字の色の、上の 8 ビットが 0 の値 @test(sake::guests bmpmake::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(&[bool], Rgb, Rgb) -> Vec<u32>)]
pub(super) fn painted(cells: &[bool], text: Rgb, back: Rgb) -> Vec<u32> {
    let word = |color: Rgb| u32::from_le_bytes([color.blue, color.green, color.red, 0]);
    cells.iter().map(|white| word(if *white { back } else { text })).collect()
}

#[cfg(kani)]
mod proofs;

/// 模様の行の読み方。どちらになるかは模様と転送先の混ぜ方で決まる (guest/patshape.golden の operations と figures)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Reading {
    /// 模様の値を写す・反転して写す・転送先と XOR する。幅 4 以上の模様は、原点からの差のとおりの画素から始まる。
    Plain,
    /// 他の混ぜ方。どの幅の模様も [`Reading::Plain`] の幅 3 以下と同じ。
    Mixed,
}

/// `Reading::Plain` で、原点からの差を符号なしで読む模様の幅の最大。
const NARROW: u32 = 3;

impl Reading {
    /// 三項の ROP の番号 `code` の読み方。
    ///
    /// # 契約
    /// - 後: 模様だけを写す 0xF0、反転して写す 0x0F、転送先と XOR する 0x5A だけが `Plain` @test(sake::guests patmix::the_default_host_matches_windows) @test(sake::guests patshape::the_default_host_matches_windows)
    /// - 変える: なし
    ///
    /// 篩型で絞らない: 番号はどの値でも (証明 gdi_tile_readings が全ての値を確かめる)
    #[flux_rs::spec(fn(u8) -> Reading)]
    pub(super) const fn of_rop3(code: u8) -> Reading {
        match code {
            0xF0 | 0x0F | 0x5A => Reading::Plain,
            _ => Reading::Mixed,
        }
    }

    /// ROP2 の形 `mode` の読み方。
    ///
    /// # 契約
    /// - 後: R2_COPYPEN・R2_NOTCOPYPEN・R2_XORPEN だけが `Plain` @kani(gdi_tile_readings) @test(sake::guests patshape::the_default_host_matches_windows)
    /// - 変える: なし
    ///
    /// 篩型で絞らない: 形はどの値でも (証明 gdi_tile_readings が全ての値を確かめる)
    #[flux_rs::spec(fn(u32) -> Reading)]
    pub(super) const fn of_rop2(mode: u32) -> Reading {
        match mode {
            4 | 7 | 13 => Reading::Plain,
            _ => Reading::Mixed,
        }
    }
}

/// 装置の座標 `left` から塗り始める行が最初に読む、幅 `size` の模様の行の中のバイトの位置 (`step` は一画素のバイト数)。
///
/// 原点より左から始まる行は、幅 3 以下の模様か [`Reading::Mixed`] なら、負の差のバイト数を符号なしの 32 ビットと読んだ余りから始まる。
/// 24 ビットの面では画素の境に揃わず、色のバイトがずれる (guest/patphase.golden)。
///
/// # 契約
/// - 前: `size` は 0 でなく、`size * step` は 2^32 より小さい
/// - 後: 模様の行のバイト数より小さい位置。原点か右から始まる行では、どちらの読み方も原点からの差のとおりの画素の先頭 @kani(gdi_tile_lead) @test(sake::guests patphase::the_default_host_matches_windows) @test(sake::guests patmix::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 位置と原点はどの値でも (余りをとるだけ)
#[flux_rs::spec(fn(u32, i32, u32, u32, Reading) -> u32)]
pub(super) fn lead(left: u32, origin: i32, size: u32, step: u32, reading: Reading) -> u32 {
    if reading == Reading::Plain && size > NARROW {
        return wrap(left, origin, size).wrapping_mul(step);
    }
    let bytes = left.wrapping_sub(origin.cast_unsigned()).wrapping_mul(step);
    bytes.checked_rem(size.wrapping_mul(step)).unwrap_or(0)
}

/// 幅 `size` の模様の行 `row` の、バイトの位置 `at` (行のバイト数で折り返す) から始まる画素の値。
///
/// # 契約
/// - 前: `step` は 1 から 4 で、`row` は一画素に一つの生の値を `size` 個以上持つ
/// - 後: 画素の境なら生の値そのまま。境でなければ (24 ビットの面だけ) 隣り合う二つの値のバイトを続けて読んだ値 @kani(gdi_tile_pixel) @test(sake::guests patphase::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 位置はどの値でも (行のバイト数で折り返す)
#[flux_rs::spec(fn(&[u32], u32, u32, u32) -> u32)]
pub(super) fn pixel(row: &[u32], at: u32, size: u32, step: u32) -> u32 {
    let whole = size.wrapping_mul(step);
    let at = at.checked_rem(whole).unwrap_or(0);
    let (index, inside) = (at.checked_div(step).unwrap_or(0), at.checked_rem(step).unwrap_or(0));
    let first = row.get(host_len(index)).copied().unwrap_or(0);
    if inside == 0 {
        return first;
    }
    let next = if index.wrapping_add(1) < size { index.wrapping_add(1) } else { 0 };
    let second = row.get(host_len(next)).copied().unwrap_or(0);
    let shift = inside.wrapping_mul(8);
    let keep = step.wrapping_mul(8).wrapping_sub(shift);
    let mask = u32::MAX.wrapping_shr(32u32.wrapping_sub(step.wrapping_mul(8)));
    (first.wrapping_shr(shift) | second.wrapping_shl(keep)) & mask
}
