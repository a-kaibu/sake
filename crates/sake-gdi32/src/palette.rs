//! 論理パレット: CreatePalette・CreateHalftonePalette・GetPaletteEntries・SelectPalette・RealizePalette と、GetObjectA のパレット。
//!
//! 全て Windows 実機 (guest/palette.golden、32 ビットの画面) で測った。項目は PALETTEENTRY の 4 バイトをそのまま
//! 持ち、peFlags (PC_RESERVED・PC_EXPLICIT・PC_NOCOLLAPSE と他の値) も変えない。32 ビットの画面では
//! RealizePalette は何も対応づけずに 0 を返す。

use sake_num::Clamped;
use sake::win::args::{Bool32, DataLength, Hdc, Hpalette, Number};
use crate::cases::Gdi32Case;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use kome::Resource;

use super::{Bitmap, Hgdi, Object, PaletteOrigin, Quad, Surface};
use sake::end::End;
use sake::win::api::{Api, api, unsupported};
use sake::win::error::WinError;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use crate::Gdi;

/// 論理パレットの関数。
pub static APIS: [Api; 6] = [
    api!(Gdi32, "CreatePalette", create_palette),
    api!(Gdi32, "GetPaletteEntries", get_palette_entries),
    api!(Gdi32, "SelectPalette", select_palette),
    api!(Gdi32, "RealizePalette", realize_palette),
    api!(Gdi32, "SetPaletteEntries", set_palette_entries),
    api!(Gdi32, "CreateHalftonePalette", create_halftone_palette),
];

impl Gdi {
    /// 論理パレットの項目。パレットでなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 論理パレットでなければ `None`
    /// - 後: `handle` が論理パレットならその項目 @test(the_palette_scenario_translated_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    pub fn palette(&self, handle: Hgdi) -> Option<&[u32]> {
        match self.objects.get(&handle) {
            Some(Object::Palette(entries, _)) => Some(entries),
            Some(Object::Dc(_) | Object::Bitmap(..) | Object::Brush(_) | Object::Pen(..) | Object::Font(..) | Object::ColorSpace(..) | Object::Region(_) | Object::MetaDc(_) | Object::Metafile(_)) | None => None,
        }
    }

    /// DC の選んでいるパレット `handle` の項目。
    ///
    /// DC の選んでいるパレットは消せないので、引けないのは状態の誤りで、無い色表として先へ進まない。
    ///
    /// # 契約
    /// - 拒む: 論理パレットでなければ `End`
    /// - 後: [`Gdi::palette`] の項目 @test(sake::guests palrgb::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    pub(crate) fn selected_palette(&self, handle: Hgdi) -> Result<&[u32], End> {
        self.palette(handle).ok_or(sake::win::state("DC の選んでいるパレットが無い"))
    }

    /// ハンドルが CreateHalftonePalette で作った中間調のパレットか。
    ///
    /// # 契約
    /// - 後: 上の通り。パレットでなければ偽 @test(sake::guests gradpal::the_default_host_matches_windows)
    /// - 変える: なし
    #[must_use]
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    pub fn halftone_palette(&self, handle: Hgdi) -> bool {
        matches!(self.objects.get(&handle), Some(Object::Palette(_, PaletteOrigin::Halftone)))
    }

    /// DIB の色表を書き換える。
    ///
    /// # 契約
    /// - 拒む: DIB でなければ `None`
    /// - 後: 書き換えられる DIB の色表を貸す @test(the_gdi_scenario_matches_windows)
    /// - 変える: self.objects
    pub fn palette_mut(&mut self, handle: Hgdi) -> Option<&mut Vec<Quad>> {
        match self.objects.get_mut(&handle) {
            Some(Object::Bitmap(Bitmap::Dib(dib), _)) => Some(&mut dib.palette),
            Some(Object::Bitmap(Bitmap::Default | Bitmap::Device(_) | Bitmap::Artwork(_), _) | Object::Brush(_) | Object::Dc(_) | Object::Palette(..) | Object::Pen(..) | Object::Font(..) | Object::ColorSpace(..) | Object::Region(_) | Object::MetaDc(_) | Object::Metafile(_)) | None => None,
        }
    }
}

include!(concat!(env!("OUT_DIR"), "/palette_table.rs"));
include!(concat!(env!("OUT_DIR"), "/halftone_table.rs"));
/// LOGPALETTE の版。
const VERSION: u16 = 0x300;
/// 作れると測った項目の数の上限。
const MEASURED_MAX: u16 = 1025;
/// GetObjectA がパレットに書く大きさ (項目の数の WORD)。
pub(super) const OBJECT_LEN: u32 = 2;
/// GetObjectA の大きさのうち、測ったものの上限。
const MEASURED_OBJECT: u32 = 124;

/// # 契約
/// - 拒む: 読めない LOGPALETTE、1025 より多い項目なら `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: NULL は 0 と ERROR_INVALID_PARAMETER。版が 0x300 でないか項目が 0 個なら 0 (最後のエラーは変えない)。他は項目をそのまま持つ論理パレットを作り、ハンドルを返す @test(the_palette_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Va,)) -> Result<Reply, End>)]
fn create_palette(ctx: &mut Ctx<'_, '_, Gdi>, (logical,): (Va,)) -> Result<Reply, End> {
    const API: &str = "CreatePalette";
    if logical.get() == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let header = abi::read_vec(ctx.core().process, ctx.env(), logical, 4).or_unsupported(API, Gdi32Case::UnreadableLogPalette)?;
    let [v0, v1, c0, c1] = <[u8; 4]>::try_from(header.as_slice()).map_err(|_| unsupported(API, Gdi32Case::UnreadableLogPalette))?;
    let (version, count) = (u16::from_le_bytes([v0, v1]), u16::from_le_bytes([c0, c1]));
    if version != VERSION || count == 0 {
        return Ok(Reply::Return(0));
    }
    if count > MEASURED_MAX {
        return Err(unsupported(API, Gdi32Case::Over1025Entries));
    }
    let bytes = abi::read_vec(ctx.core().process, ctx.env(), logical.wrapping_add(4), usize::from(count).saturating_mul(4)).or_unsupported(API, Gdi32Case::UnreadableLogPalette)?;
    let (words, _) = bytes.as_chunks::<4>();
    let entries: Vec<u32> = words.iter().map(|word| u32::from_le_bytes(*word)).collect();
    let handle = ctx.dll_mut().insert(Object::Palette(entries, PaletteOrigin::Listed)).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// # 契約
/// - 拒む: 画面の DC でも NULL でもない DC なら `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 測った 256 項目 [`HALFTONE_ENTRIES`] の論理パレットを作ってハンドルを返す。画面の DC と NULL で同じで、最後のエラーは変えない (Windows 実機 guest/halftone.golden) @test(sake::guests halftone::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc,)) -> Result<Reply, End>)]
fn create_halftone_palette(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (Hdc,)) -> Result<Reply, End> {
    const API: &str = "CreateHalftonePalette";
    if dc.0 != 0 && !matches!(super::api::dc_ref_of(ctx.dll(), API, dc.0)?.surface, Surface::Screen) {
        return Err(unsupported(API, Gdi32Case::HalftoneOtherDc));
    }
    let handle = ctx.dll_mut().insert(Object::Palette(HALFTONE_ENTRIES.to_vec(), PaletteOrigin::Halftone)).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// # 契約
/// - 拒む: パレットでない GDI のオブジェクト、NULL の出力先で 0 でない始め、項目の数より後の始め、書けない出力先なら `End`
/// - 後: GDI のオブジェクトでないハンドル (消したパレットなど) は 0 と ERROR_INVALID_HANDLE。出力先が NULL なら項目の数。他は `start` からの項目を `count` 個まで (項目の終わりまで) 書いてその数を返す。最後のエラーは変えない @test(the_palette_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hpalette, Number, DataLength, Va)) -> Result<Reply, End>)]
fn get_palette_entries(ctx: &mut Ctx<'_, '_, Gdi>, (palette, start, count, out): (Hpalette, Number, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "GetPaletteEntries";
    let entries = match ctx.dll().palette(Hgdi(palette.0)) {
        Some(entries) => entries,
        None if ctx.dll().get(Hgdi(palette.0)).is_some() || ctx.dll().is_stock(Hgdi(palette.0)) => return Err(unsupported(API, Gdi32Case::NonPaletteGdiObject)),
        None => return ctx.fail(WinError::INVALID_HANDLE, 0),
    };
    let total = u32::from(count_of(entries));
    if out.get() == 0 {
        if start.0 != 0 {
            return Err(unsupported(API, Gdi32Case::NullOutNonzeroStart));
        }
        return Ok(Reply::Return(total));
    }
    if start.0 > total {
        return Err(unsupported(API, Gdi32Case::StartBeyondCount));
    }
    let shown = count.0.min(total.saturating_sub(start.0));
    let end = start.0.saturating_add(shown);
    let mut bytes = Vec::new();
    for (entry, index) in entries.iter().zip(0u32..) {
        if index >= start.0 && index < end {
            bytes.extend_from_slice(&entry.to_le_bytes());
        }
    }
    abi::write_bytes(ctx.core().process, ctx.env(), out, &bytes).or_unsupported(API, Gdi32Case::UnwritableOut)?;
    Ok(Reply::Return(shown))
}

/// # 契約
/// - 拒む: DC でない、パレットでないなら `End`
/// - 後: DC の選ぶパレットを `palette` にし、前に選んでいたパレットを返す (bForceBackground に関わらず。最後のエラーは変えない) @test(the_palette_scenario_translated_matches_windows) @test(sake::guests winpal::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Hpalette, Bool32)) -> Result<Reply, End>)]
fn select_palette(ctx: &mut Ctx<'_, '_, Gdi>, (dc, palette, _): (Hdc, Hpalette, Bool32)) -> Result<Reply, End> {
    const API: &str = "SelectPalette";
    if ctx.dll().palette(Hgdi(palette.0)).is_none() {
        return Err(unsupported(API, Gdi32Case::NotPalette));
    }
    let state = ctx.dll_mut().dc_state_mut(Hgdi(dc.0)).ok_or(unsupported(API, Gdi32Case::NotDc))?;
    let old = state.palette;
    state.palette = Hgdi(palette.0);
    Ok(Reply::Return(old.0))
}

/// # 契約
/// - 拒む: パレットでない GDI のオブジェクト、読めない項目なら `End`
/// - 後: GDI のオブジェクトでないハンドルは 0 と ERROR_INVALID_HANDLE。他は始めの位置から項目を書き換え、パレットの終わりまでに収まった数を返す (終わりを超える分は書かない)。最後のエラーは変えない @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hpalette, Number, DataLength, Va)) -> Result<Reply, End>)]
fn set_palette_entries(ctx: &mut Ctx<'_, '_, Gdi>, (palette, start, count, entries): (Hpalette, Number, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "SetPaletteEntries";
    let Some(total) = ctx.dll().palette(Hgdi(palette.0)).map(|entries| u32::from(count_of(entries))) else {
        if ctx.dll().get(Hgdi(palette.0)).is_some() || ctx.dll().is_stock(Hgdi(palette.0)) {
            return Err(unsupported(API, Gdi32Case::NonPaletteGdiObject));
        }
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    };
    let shown = count.0.min(total.saturating_sub(start.0));
    let mut bytes = Vec::new();
    for index in 0..shown {
        let at_entry = entries.wrapping_add(index.wrapping_mul(4));
        let word = abi::read_vec(ctx.core().process, ctx.env(), at_entry, 4).or_unsupported(API, Gdi32Case::UnreadableItem)?;
        bytes.push(u32::from_le_bytes(<[u8; 4]>::try_from(word.as_slice()).map_err(|_| unsupported(API, Gdi32Case::UnreadableItem))?));
    }
    let Some(Object::Palette(target, _)) = ctx.dll_mut().get_mut(Hgdi(palette.0)) else { return Err(unsupported(API, Gdi32Case::NonPaletteGdiObject)) };
    for (word, index) in bytes.iter().zip(0u32..) {
        let slot = usize::clamped(start.0.wrapping_add(index));
        if let Some(cell) = target.get_mut(slot) {
            *cell = *word;
        }
    }
    Ok(Reply::Return(shown))
}

/// # 契約
/// - 拒む: DC でない、既定でないビットマップを選んだメモリ DC なら `End`
/// - 後: 32 ビットの画面の DC、ウィンドウの DC、既定のビットマップのメモリ DC は、何も対応づけずに 0 を返す (最後のエラーは変えない) @test(the_palette_scenario_translated_matches_windows) @test(sake::guests winpal::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc,)) -> Result<Reply, End>)]
fn realize_palette(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (Hdc,)) -> Result<Reply, End> {
    const API: &str = "RealizePalette";
    match ctx.dll().dc_ref(Hgdi(dc.0)).map(|dc| dc.surface) {
        Some(Surface::Screen | Surface::Window(_) | Surface::Frame(_)) => Ok(Reply::Return(0)),
        Some(Surface::Bitmap(bitmap)) if bitmap == ctx.dll().default_bitmap() => Ok(Reply::Return(0)),
        Some(Surface::Bitmap(_)) => Err(unsupported(API, Gdi32Case::MemoryDcWithBitmap)),
        None => Err(unsupported(API, Gdi32Case::NotDc)),
    }
}

/// GetObjectA のパレット: 項目の数を WORD で書く。
///
/// # 契約
/// - 拒む: 124 より大きい大きさ、出力先が NULL で 0 と 2 でない大きさ、書けない出力先なら `End`
/// - 後: 出力先が NULL なら 2。大きさが 2 より小さければ何も書かずに 0。他は項目の数を WORD で書いて 2 (最後のエラーは変えない) @test(the_palette_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &[u32], u32, u32) -> Result<Reply, End>)]
pub(super) fn palette_object(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, entries: &[u32], size: u32, out: u32) -> Result<Reply, End> {
    if out == 0 {
        return Ok(Reply::Return(OBJECT_LEN));
    }
    if size > MEASURED_OBJECT {
        return Err(unsupported(api, Gdi32Case::PaletteSizeAbove124));
    }
    if size < OBJECT_LEN {
        return Ok(Reply::Return(0));
    }
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(out), &count_of(entries).to_le_bytes()).or_unsupported(api, Gdi32Case::UnwritableOut)?;
    Ok(Reply::Return(OBJECT_LEN))
}

/// 項目の数。作れる項目は 1025 個までなので u16 に収まる (収まらなければ u16 の最大で止まる)。
///
/// # 契約
/// - 後: `entries` の長さ (u16 の最大で止まる) @test(the_palette_scenario_translated_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
fn count_of(entries: &[u32]) -> u16 {
    entries.iter().fold(0, |count: u16, _| count.saturating_add(1))
}
