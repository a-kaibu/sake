//! 装置のパレットと近い色と論理パレットの書き換え: GetSystemPaletteEntries・GetSystemPaletteUse・
//! SetSystemPaletteUse・GetNearestColor・GetNearestPaletteIndex・AnimatePalette・ResizePalette。
//!
//! 全て Windows 実機 (guest/palsys.golden と guest/gdifault.golden、32 ビットの画面) で測った。画面にパレットは無いので、
//! 装置のパレットの数と使い方は 0 を返すが、項目は書く: 0 から 9 と 246 から 255 が標準のパレットの 20 色で、間は 0。

use sake_core::end::Broken;
use sake_num::{Absent, Clamped as _, OrAbsent, host_len};
use sake_raster::color::Rgb;
use sake_winapi::args::{Color, DataLength, Hdc, Hpalette, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::{Asked, Palettes, Table, animated, byte_len, nearest_entry, resized, span};
use crate::cases::Gdi32Case;
use crate::colorref::{BLACK, ColorRef, Kind, entry};
use crate::dc::Hgdi;
use crate::surface::{Depth, Quad, from_raw, to_raw};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// TRUE と FALSE。
const TRUE: u32 = 1;
const FALSE: u32 = 0;
/// CLR_INVALID。
const CLR_INVALID: u32 = 0xFFFF_FFFF;
/// 装置のパレットの項目の数。
const SYSTEM_ENTRIES: u32 = 256;
/// 装置のパレットの後ろの標準の色の最初の番号。
const SYSTEM_TAIL: u32 = 246;
/// SYSPAL_ERROR: 画面が装置のパレットを持たない (GetDeviceCaps の RASTERCAPS に RC_PALETTE が無い)。
pub const NO_PALETTE: u32 = 0;

/// DC の表せる色。
#[derive(Clone, Copy, Debug)]
pub enum Depths<'a> {
    /// 色をそのまま持てる (24 ビットと 32 ビット)。
    True,
    /// 16 ビットの形式。
    High(Depth),
    /// 色表の番号。
    Table(&'a [Quad]),
}

/// 装置のパレットの `index` 番目の項目。0 から 9 は標準のパレットの同じ番号、246 から 255 は標準のパレットの後ろの
/// 10 色、他は 0。
fn system_entry(standard: &[u32], index: u32) -> u32 {
    let at = if index >= SYSTEM_TAIL { index.wrapping_sub(SYSTEM_TAIL).wrapping_add(10) } else if index < 10 { index } else { return 0 };
    standard.get(host_len(at)).copied().absent(Absent::PastEnd, 0)
}

/// `GetSystemPaletteEntries`: 出力先が NULL でなければ項目を書く。返す値は常に 0 で、NULL の DC だけは
/// ERROR_INVALID_HANDLE も書く。
///
/// # Errors
///
/// 書けない出力先。
pub fn get_system_palette_entries(palettes: Palettes<'_>, (dc, start, count, out): (Hdc, Number, DataLength, Va)) -> Result<Answer, Halt> {
    let Palettes { table, mut guest } = palettes;
    let standard = table.default_entries();
    let mut bytes = Vec::new();
    for index in span(Asked { start: start.0, count: count.0 }, SYSTEM_ENTRIES) {
        bytes.extend_from_slice(&system_entry(standard, index).to_le_bytes());
    }
    if out.get() != 0 && !bytes.is_empty() {
        refuse_fault(guest.write(out, &bytes), Gdi32Case::UnwritableOut)?;
    }
    if dc.0 == 0 {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, 0));
    }
    Ok(Answer::new(0))
}

/// `GetSystemPaletteUse`: パレットのない画面なので 0 (NULL の DC でも同じ)。
///
/// # Errors
///
/// 無い。
pub const fn get_system_palette_use(_: Palettes<'_>, (_,): (Hdc,)) -> Result<Answer, Halt> {
    Ok(Answer::new(NO_PALETTE))
}

/// `SetSystemPaletteUse`: パレットのない画面なので 0 (どの値でも、NULL の DC でも同じ)。
///
/// # Errors
///
/// 無い。
pub const fn set_system_palette_use(_: Palettes<'_>, (_, _): (Hdc, Number)) -> Result<Answer, Halt> {
    Ok(Answer::new(NO_PALETTE))
}

/// 論理パレットの項目が `entries` の DC の、COLORREF `color` に最も近い、`depths` で表せる色。
///
/// 直の色は、色表の形式なら最も近い色表の色、他はそのまま。PALETTEINDEX の色は 16 ビットの形式なら 5 か 6 ビットへ
/// 丸めて戻した色。DIBINDEX は色表の色 (無い番号は色表の最初の色)、色表の無い形式では下の 24 ビットの色。
fn nearest_color(color: ColorRef, entries: &[u32], depths: Depths<'_>) -> Rgb {
    let kind = color.kind();
    let wanted = match kind {
        Kind::Rgb(color) => color,
        Kind::Palette(index) => entry(entries, index),
        Kind::Table(index, color) => return match depths {
            Depths::Table(table) => table.get(usize::from(index)).or(table.first()).map(|quad| quad.rgb()).absent(Absent::Empty, BLACK),
            Depths::True | Depths::High(_) => color,
        },
    };
    match depths {
        Depths::Table(table) => wanted.nearest(table).and_then(|index| table.get(host_len(index))).map(|quad| quad.rgb()).absent(Absent::Empty, BLACK),
        Depths::High(depth) if matches!(kind, Kind::Palette(_)) => to_raw(wanted, depth, &[]).and_then(|raw| from_raw(raw, depth, &[])).absent(Absent::OutOfRange, wanted),
        Depths::True | Depths::High(_) => wanted,
    }
}

/// `GetNearestColor`: DC でなければ CLR_INVALID。他は DC で表せる最も近い色。
///
/// # Errors
///
/// 色表が空の 8 ビット以下の DIB と、DC の選んでいるパレットが無い壊れた状態。
pub fn get_nearest_color(palettes: Palettes<'_>, (dc, color): (Hdc, Color)) -> Result<Answer, Halt> {
    let Palettes { table, .. } = palettes;
    let Some((depths, palette)) = table.canvas(Hgdi(dc.0)) else { return Ok(Answer::new(CLR_INVALID)) };
    let empty = match depths {
        Depths::Table(colors) => colors.is_empty(),
        Depths::True | Depths::High(_) => false,
    };
    if empty {
        return Err(Halt::Refused(Gdi32Case::DibEmptyColorTable.into()));
    }
    let entries = table.entries(palette).ok_or(Halt::Broken(Broken::State("DC の選んでいるパレットが無い")))?;
    Ok(Answer::new(nearest_color(ColorRef::new(color.0), entries, depths).colorref()))
}

/// `GetNearestPaletteIndex`: 色に最も近い項目の番号。直の色と PALETTEINDEX 以外は黒に近い項目。パレットでなければ
/// CLR_INVALID。
///
/// # Errors
///
/// 無い。
pub fn get_nearest_palette_index(palettes: Palettes<'_>, (palette, color): (Hpalette, Color)) -> Result<Answer, Halt> {
    let Palettes { table, .. } = palettes;
    let Some(entries) = table.entries(Hgdi(palette.0)) else { return Ok(Answer::new(CLR_INVALID)) };
    let wanted = match ColorRef::new(color.0).kind() {
        Kind::Rgb(color) | Kind::Table(_, color) => color,
        Kind::Palette(index) => entry(entries, index),
    };
    let standard = Hgdi(palette.0) == table.default_palette();
    Ok(Answer::new(nearest_entry(entries, wanted, standard).absent(Absent::Empty, CLR_INVALID)))
}

/// 作った論理パレットの項目 (標準のパレットは変えられない)。
fn made(table: &mut dyn Table, palette: Hgdi) -> Option<&mut Vec<u32>> {
    if table.is_stock(palette) {
        return None;
    }
    table.entries_mut(palette)
}

/// `AnimatePalette`: 作ったパレットの範囲のうち PC_RESERVED の項目だけを替えて TRUE。始めが終わり以後、0 個、NULL の
/// 項目、作ったパレットでないハンドルは FALSE。
///
/// # Errors
///
/// NULL でない読めない項目。
pub fn animate_palette(palettes: Palettes<'_>, (palette, start, count, entries): (Hpalette, Number, DataLength, Va)) -> Result<Answer, Halt> {
    let Palettes { table, mut guest } = palettes;
    let Some(total) = made(table, Hgdi(palette.0)).map(|entries| entries.len()) else { return Ok(Answer::new(FALSE)) };
    let shown = span(Asked { start: start.0, count: count.0 }, u32::clamped(total));
    if shown.is_empty() || entries.get() == 0 {
        return Ok(Answer::new(FALSE));
    }
    let len = host_len(byte_len(u32::clamped(shown.count())));
    let bytes = refuse_fault(guest.read_vec(entries, len), Gdi32Case::UnreadableItem)?;
    if let Some(target) = made(table, Hgdi(palette.0)) {
        animated(target, host_len(start.0), bytes.as_chunks::<4>().0);
    }
    Ok(Answer::new(TRUE))
}

/// `ResizePalette`: 作ったパレットを 1 から 1024 個にして (増えた項目は 0) TRUE。他の数と、作ったパレットでない
/// ハンドルは変えずに FALSE。
///
/// # Errors
///
/// 無い。
pub fn resize_palette(palettes: Palettes<'_>, (palette, count): (Hpalette, DataLength)) -> Result<Answer, Halt> {
    let Palettes { table, .. } = palettes;
    let Some(entries) = made(table, Hgdi(palette.0)) else { return Ok(Answer::new(FALSE)) };
    Ok(Answer::new(if resized(entries, count.0) { TRUE } else { FALSE }))
}
