//! 論理パレットの関数: CreatePalette・CreateHalftonePalette・GetPaletteEntries・SetPaletteEntries・SelectPalette・
//! RealizePalette と、GetObjectA のパレット。
//!
//! 全て Windows 実機 (guest/palette.golden、32 ビットの画面) で測った。項目は PALETTEENTRY の 4 バイトをそのまま
//! 持ち、peFlags (PC_RESERVED・PC_EXPLICIT・PC_NOCOLLAPSE と他の値) も変えない。32 ビットの画面では
//! RealizePalette は何も対応づけずに 0 を返す。

use kome::Resource;
use sake_num::{Clamped as _, host_len};
use sake_winapi::args::{Bool32, DataLength, Hdc, Hpalette, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::{Asked, PaletteOrigin, Palettes, Selection, Table, byte_len, span};
use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::regions::{Array, element};
use crate::state::Surface;

#[cfg(test)]
mod tests;

/// LOGPALETTE の版。
const VERSION: u16 = 0x300;
/// 作れると測った項目の数の上限。
const MEASURED_MAX: u16 = 1025;
/// GetObjectA がパレットに書く大きさ (項目の数の WORD)。
pub const OBJECT_LEN: u32 = 2;
/// GetObjectA の大きさのうち、測ったものの上限。
const MEASURED_OBJECT: u32 = 124;

fn refused(case: Gdi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// `CreatePalette`: NULL は 0 と ERROR_INVALID_PARAMETER。版が 0x300 でないか項目が 0 個なら 0 (最後のエラーは
/// 変えない)。他は項目をそのまま持つ論理パレットを作り、ハンドルを返す。
///
/// # Errors
///
/// 読めない LOGPALETTE、1025 より多い項目、ハンドルが尽きたとき。
pub fn create_palette(palettes: Palettes<'_>, (logical,): (Va,)) -> Result<Answer, Halt> {
    let Palettes { table, mut guest } = palettes;
    if logical.get() == 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    let unreadable = Gdi32Case::UnreadableLogPalette;
    let [v0, v1, c0, c1] = refuse_fault(guest.read::<4>(logical), unreadable)?;
    let (version, count) = (u16::from_le_bytes([v0, v1]), u16::from_le_bytes([c0, c1]));
    if version != VERSION || count == 0 {
        return Ok(Answer::new(0));
    }
    if count > MEASURED_MAX {
        return Err(refused(Gdi32Case::Over1025Entries));
    }
    let bytes = refuse_fault(guest.read_vec(logical.wrapping_add(4), host_len(byte_len(u32::from(count)))), unreadable)?;
    let entries = bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
    let handle = table.add(entries, PaletteOrigin::Listed).ok_or(Halt::Exhausted(Resource::Objects))?;
    Ok(Answer::new(handle.0))
}

/// `CreateHalftonePalette`: 測った 256 項目の論理パレットを作る。画面の DC と NULL で同じで、最後のエラーは変えない
/// (guest/halftone.golden)。
///
/// # Errors
///
/// 画面の DC でも NULL でもない DC、ハンドルが尽きたとき。
pub fn create_halftone_palette(palettes: Palettes<'_>, (dc,): (Hdc,)) -> Result<Answer, Halt> {
    let Palettes { table, .. } = palettes;
    if dc.0 != 0 && table.surface(Hgdi(dc.0)).ok_or(refused(Gdi32Case::NotDc))? != Surface::Screen {
        return Err(refused(Gdi32Case::HalftoneOtherDc));
    }
    let entries = table.halftone_entries().to_vec();
    let handle = table.add(entries, PaletteOrigin::Halftone).ok_or(Halt::Exhausted(Resource::Objects))?;
    Ok(Answer::new(handle.0))
}

/// パレットでないハンドルの答え: 他の GDI のオブジェクトは拒み、オブジェクトでなければ 0 と ERROR_INVALID_HANDLE。
fn not_palette(table: &dyn Table, handle: Hgdi) -> Result<Answer, Halt> {
    if table.is_object(handle) || table.is_stock(handle) {
        return Err(refused(Gdi32Case::NonPaletteGdiObject));
    }
    Ok(Answer::fail(WinError::INVALID_HANDLE, 0))
}

/// `GetPaletteEntries`: 出力先が NULL なら項目の数。他は `start` からの項目を `count` 個まで書いてその数。
///
/// # Errors
///
/// パレットでない GDI のオブジェクト、NULL の出力先で 0 でない始め、項目の数より後の始め、書けない出力先。
pub fn get_palette_entries(palettes: Palettes<'_>, (palette, start, count, out): (Hpalette, Number, DataLength, Va)) -> Result<Answer, Halt> {
    let Palettes { table, mut guest } = palettes;
    let Some(entries) = table.entries(Hgdi(palette.0)) else { return not_palette(table, Hgdi(palette.0)) };
    let total = u32::from(count_of(entries));
    if out.get() == 0 {
        if start.0 != 0 {
            return Err(refused(Gdi32Case::NullOutNonzeroStart));
        }
        return Ok(Answer::new(total));
    }
    if start.0 > total {
        return Err(refused(Gdi32Case::StartBeyondCount));
    }
    let asked = span(Asked { start: start.0, count: count.0 }, total);
    let mut bytes = Vec::new();
    for (entry, index) in entries.iter().zip(0u32..) {
        if asked.contains(&index) {
            bytes.extend_from_slice(&entry.to_le_bytes());
        }
    }
    refuse_fault(guest.write(out, &bytes), Gdi32Case::UnwritableOut)?;
    Ok(Answer::new(u32::clamped(asked.count())))
}

/// `SelectPalette`: DC の選ぶパレットを替えて前のものを返す (bForceBackground に関わらず)。
///
/// # Errors
///
/// DC でないかパレットでないハンドル。
pub fn select_palette(palettes: Palettes<'_>, (dc, palette, _): (Hdc, Hpalette, Bool32)) -> Result<Answer, Halt> {
    let Palettes { table, .. } = palettes;
    if table.entries(Hgdi(palette.0)).is_none() {
        return Err(refused(Gdi32Case::NotPalette));
    }
    let old = table.swap(Selection { dc: Hgdi(dc.0), palette: Hgdi(palette.0) }).ok_or(refused(Gdi32Case::NotDc))?;
    Ok(Answer::new(old.0))
}

/// `SetPaletteEntries`: 始めの位置から項目を書き換え、パレットの終わりまでに収まった数を返す。
///
/// # Errors
///
/// パレットでない GDI のオブジェクトと、読めない項目。
pub fn set_palette_entries(palettes: Palettes<'_>, (palette, start, count, entries): (Hpalette, Number, DataLength, Va)) -> Result<Answer, Halt> {
    let Palettes { table, mut guest } = palettes;
    let Some(total) = table.entries(Hgdi(palette.0)).map(|entries| u32::from(count_of(entries))) else { return not_palette(table, Hgdi(palette.0)) };
    let asked = span(Asked { start: start.0, count: count.0 }, total);
    let mut words = Vec::new();
    for index in 0..u32::clamped(asked.clone().count()) {
        let at = Va::new(element(Array { base: entries.get(), stride: 4 }, index));
        words.push(u32::from_le_bytes(refuse_fault(guest.read::<4>(at), Gdi32Case::UnreadableItem)?));
    }
    let target = table.entries_mut(Hgdi(palette.0)).ok_or(refused(Gdi32Case::NonPaletteGdiObject))?;
    for (word, slot) in words.iter().zip(asked.clone()) {
        if let Some(cell) = target.get_mut(host_len(slot)) {
            *cell = *word;
        }
    }
    Ok(Answer::new(u32::clamped(asked.count())))
}

/// `RealizePalette`: 32 ビットの画面の DC、ウィンドウの DC、既定のビットマップのメモリ DC は、何も対応づけずに 0。
///
/// # Errors
///
/// DC でないハンドルと、既定でないビットマップを選んだメモリ DC。
pub fn realize_palette(palettes: Palettes<'_>, (dc,): (Hdc,)) -> Result<Answer, Halt> {
    let Palettes { table, .. } = palettes;
    match table.surface(Hgdi(dc.0)) {
        Some(Surface::Screen | Surface::Window(_) | Surface::Frame(_)) => Ok(Answer::new(0)),
        Some(Surface::Bitmap(bitmap)) if bitmap == table.default_bitmap() => Ok(Answer::new(0)),
        Some(Surface::Bitmap(_)) => Err(refused(Gdi32Case::MemoryDcWithBitmap)),
        None => Err(refused(Gdi32Case::NotDc)),
    }
}

/// GetObjectA のパレット: 出力先が NULL なら 2。大きさが 2 より小さければ何も書かずに 0。他は項目の数を WORD で
/// 書いて 2。
///
/// # Errors
///
/// 124 より大きい大きさと、書けない出力先。
pub fn palette_object(mut guest: Guest<'_>, entries: &[u32], size: u32, out: Va) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(Answer::new(OBJECT_LEN));
    }
    if size > MEASURED_OBJECT {
        return Err(refused(Gdi32Case::PaletteSizeAbove124));
    }
    if size < OBJECT_LEN {
        return Ok(Answer::new(0));
    }
    refuse_fault(guest.write(out, &count_of(entries).to_le_bytes()), Gdi32Case::UnwritableOut)?;
    Ok(Answer::new(OBJECT_LEN))
}

/// 項目の数。作れる項目は 1025 個までなので u16 に収まる (収まらなければ u16 の最大で止まる)。
fn count_of(entries: &[u32]) -> u16 {
    entries.iter().fold(0, |count: u16, _| count.saturating_add(1))
}
