//! DIB の色表を読み書きする関数: `SetDIBColorTable`・`GetDIBColorTable`。
//!
//! Windows 実機 (guest/compatbits.golden) で測った。

#[cfg(test)]
mod tests;

use core::ops::Range;

use sake_core::end::Broken;
use sake_num::host_len;
use sake_winapi::args::{DataLength, Hdc, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use crate::brushing::MONO_TABLE;
use crate::brushing::calls::quads;
use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::measures::entry_bytes;
use crate::selecting::{Entries, entries_of};
use crate::state::{Bitmap, DcState};
use crate::surface::{Depth, Quad};

/// 処理の関数が借りる状態。
pub trait Table {
    /// DC の状態。DC でなければ `None`。
    fn state(&self, dc: Hgdi) -> Option<&DcState>;

    /// ビットマップの中身。
    fn bitmap(&self, handle: Hgdi) -> Option<&Bitmap>;

    /// DIB の色表。
    fn palette_mut(&mut self, handle: Hgdi) -> Option<&mut Vec<Quad>>;
}

/// 処理の関数の引数のほかに借りるもの。
pub struct Colors<'a> {
    /// オブジェクトの表。
    pub table: &'a mut dyn Table,
    /// 色を置くゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 扱わない理由で止まる。
fn refused(case: Gdi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 内部の不変条件の違反。
const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// DC の状態。DC でなければ扱わない。
fn current(table: &dyn Table, dc: Hdc) -> Result<&DcState, Halt> {
    table.state(Hgdi(dc.0)).ok_or_else(|| refused(Gdi32Case::NotDc))
}

/// 色表の範囲。
struct Chosen {
    bitmap: Hgdi,
    range: Range<usize>,
}

/// DC が選んでいる 8 ビット以下の DIB の色表の範囲 `start..start + count`。
fn table_range(table: &dyn Table, dc: Hdc, (start, count): (Number, DataLength)) -> Result<Chosen, Halt> {
    let bitmap = current(table, dc)?.bitmap();
    let Some((bitmap, Bitmap::Dib(dib))) = bitmap.and_then(|handle| table.bitmap(handle).map(|held| (handle, held))) else {
        return Err(refused(Gdi32Case::DibWithoutColorTable));
    };
    match dib.layout.depth() {
        Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8 => {}
        Depth::Rgb555 | Depth::Rgb565 | Depth::Rgb24 | Depth::Rgb32 => return Err(refused(Gdi32Case::DibWithoutColorTable)),
    }
    let entries = Entries { start: host_len(start.0), count: host_len(count.0), len: dib.palette.len() };
    let (first, end) = entries_of(entries).ok_or_else(|| refused(Gdi32Case::RangeBeyondColorTable))?;
    Ok(Chosen { bitmap, range: first..end })
}

/// `SetDIBColorTable`: 色表の範囲を読んだ色で置き換え、`count` を返す。
///
/// # Errors
///
/// DC でないハンドル、色表の無い DC、色表の外の範囲、読めない色。
pub fn set_dib_color_table(mut lent: Colors<'_>, (dc, start, count, colors): (Hdc, Number, DataLength, Va)) -> Result<Answer, Halt> {
    let Chosen { bitmap, range } = table_range(lent.table, dc, (start, count))?;
    let bytes = refuse_fault(lent.guest.read_vec(colors, entry_bytes(range.clone())), Gdi32Case::UnreadableColor)?;
    let palette = lent.table.palette_mut(bitmap).ok_or_else(|| broken("色表が無い"))?;
    let slots = palette.get_mut(range).ok_or_else(|| broken("色表の範囲"))?;
    for (slot, quad) in slots.iter_mut().zip(quads(&bytes)) {
        *slot = quad;
    }
    Ok(Answer::new(count.0))
}

/// `GetDIBColorTable`: 色表の範囲を `RGBQUAD` の並びで書き、`count` を返す。`count` が 0 なら 0 を返し、最後のエラーは
/// 変えない。装置のビットマップと色表の無い DIB (16・24・32 ビット) は `ERROR_INVALID_HANDLE` で 0。既定のビットマップは
/// 黒と白の 2 色まで (数もその残りまでに切る)。
///
/// # Errors
///
/// DC でないハンドル、ウィンドウか画面の DC、色表の外の範囲、書けない出力先。
pub fn get_dib_color_table(mut lent: Colors<'_>, (dc, start, count, colors): (Hdc, Number, DataLength, Va)) -> Result<Answer, Halt> {
    let selected = current(lent.table, dc)?.bitmap().and_then(|bitmap| lent.table.bitmap(bitmap));
    let tableless = match selected {
        Some(Bitmap::Device(_) | Bitmap::Artwork(_)) => true,
        Some(Bitmap::Dib(dib)) => matches!(dib.layout.depth(), Depth::Rgb555 | Depth::Rgb565 | Depth::Rgb24 | Depth::Rgb32),
        Some(Bitmap::Default) | None => false,
    };
    if count.0 == 0 && selected.is_some() {
        return Ok(Answer::new(0));
    }
    if tableless {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, 0));
    }
    if matches!(selected, Some(Bitmap::Default)) {
        let rest = MONO_TABLE.get(host_len(start.0)..).filter(|rest| !rest.is_empty()).ok_or_else(|| refused(Gdi32Case::RangeBeyondColorTable))?;
        let shown: Vec<Quad> = rest.iter().take(host_len(count.0)).copied().collect();
        let written = sake_num::len32(shown.len()).ok_or_else(|| broken("色表の長さ"))?;
        write_quads(&mut lent.guest, colors, &shown)?;
        return Ok(Answer::new(written));
    }
    let Chosen { bitmap, range } = table_range(lent.table, dc, (start, count))?;
    let Some(Bitmap::Dib(dib)) = lent.table.bitmap(bitmap) else { return Err(broken("色表が無い")) };
    let shown = dib.palette.get(range).ok_or_else(|| broken("色表の範囲"))?;
    write_quads(&mut lent.guest, colors, shown)?;
    Ok(Answer::new(count.0))
}

/// 色を `RGBQUAD` の並びで書く。
fn write_quads(guest: &mut Guest<'_>, at: Va, colors: &[Quad]) -> Result<(), Halt> {
    let bytes: Vec<u8> = colors.iter().flat_map(|quad| quad.bytes()).collect();
    refuse_fault(guest.write(at, &bytes), Gdi32Case::UnwritableOut)
}
