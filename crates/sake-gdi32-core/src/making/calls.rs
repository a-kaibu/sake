//! 装置のビットマップを作る関数: CreateBitmap・CreateBitmapIndirect・CreateCompatibleBitmap・
//! CreateDiscardableBitmap・CreateDIBitmap。
//!
//! 全て Windows 実機 (guest/bmpmake.golden・guest/dibmono.golden・guest/gdifault.golden) で測った。
//! - 幅か高さが 0 なら、他の符号によらず標準のオブジェクトの 1x1 の白黒のビットマップを返す。
//! - 白黒 (1 ビット) と画面と同じ 32 ビットのビットマップを作る。32 ビットの画素は上の 8 ビットまで残る。
//! - `CreateDIBitmap` は見出しの大きさのビットマップを DC と互換の形で作り、CBM_INIT なら DIB の画素で埋める。白黒へは、
//!   色表のある DIB なら色表の白に最も近い番号だけ、他なら真っ白だけが白になる。

use kome::Resource;
use sake_core::end::Broken;
use sake_geom::Size;
use sake_num::host_len;

use sake_winapi::args::{Extent, Hdc, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::{Extents, Fields, Lines, Row, Shape, apply_mono_bits, apply_screen_bits, extent, format_of, pixel_count, row_bytes, whole_rows};
use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::mono::{BLACK, Cells};
use crate::state::{Bitmap, Device, Format, Spare, Surface};

pub use dib::create_di_bitmap;

mod dib;
#[cfg(test)]
mod tests;

/// BITMAP の長さ。
const BITMAP_LEN: usize = 24;
/// BITMAP の bmBitsPixel の位置 (Windows が最初に読む欄)。
const BITS_PIXEL: u32 = 18;

/// DC の描く先とビットマップの表。
pub trait Table {
    /// DC の作成時に選ばれている 1×1 のビットマップ。
    fn default_bitmap(&self) -> Hgdi;

    /// DC の描く先。DC でなければ `None`。
    fn surface(&self, dc: Hgdi) -> Option<Surface>;

    /// ビットマップ。
    fn bitmap(&self, handle: Hgdi) -> Option<&Bitmap>;

    /// 装置のビットマップを足す。ハンドルが尽きれば `None`。
    fn add_bitmap(&mut self, bitmap: Device) -> Option<Hgdi>;
}

/// ビットマップを作る関数の借りる状態。
pub struct Making<'a> {
    /// ビットマップの表。
    pub table: &'a mut dyn Table,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

fn refused(case: Gdi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 装置のビットマップの形式の、画素の持ち方。
const fn cells_kind(format: Format) -> Cells {
    match format {
        Format::Mono => Cells::Mono,
        Format::Screen => Cells::Screen,
    }
}

/// 画素の持ち方の、装置のビットマップの形式。
const fn format_kind(cells: Cells) -> Format {
    match cells {
        Cells::Mono => Format::Mono,
        Cells::Screen => Format::Screen,
    }
}

/// 装置のビットマップを登録してハンドルを返す。
fn insert(table: &mut dyn Table, bitmap: Device) -> Result<Answer, Halt> {
    let handle = table.add_bitmap(bitmap).ok_or(Halt::Exhausted(Resource::Objects))?;
    Ok(Answer::new(handle.0))
}

/// 全ての画素が 0 の装置のビットマップ。
fn blank(format: Format, size: Size<u32>) -> Result<Device, Halt> {
    let count = pixel_count(size).ok_or(refused(Gdi32Case::TooManyPixels))?;
    Ok(Device { width: size.width, height: size.height, format, pixels: vec![BLACK; host_len(count)], spare: Spare::Zero })
}

/// 画素の並びの番地と、一行のバイト数。
#[derive(Clone, Copy)]
struct Source {
    data: u32,
    stride: u32,
}

/// 上の行からの画素 (`data` が NULL なら全て 0) のビットマップを作る。白黒は上のビットから、1 が白。
fn from_rows(making: Making<'_>, format: Format, size: Size<u32>, Source { data, stride }: Source) -> Result<Answer, Halt> {
    let Making { table, mut guest } = making;
    let mut made = blank(format, size)?;
    if data != 0 {
        let lines = Lines { stride, used: row_bytes(cells_kind(format), size.width), height: size.height };
        let bytes = refuse_fault(guest.read_vec(Va::new(data), host_len(lines.whole())), Gdi32Case::UnreadablePixels)?;
        let rows = lines.gather(&bytes).ok_or(Halt::Broken(Broken::State("行の画素")))?;
        match format {
            Format::Mono => apply_mono_bits(&mut made, &rows),
            Format::Screen => apply_screen_bits(&mut made, &rows),
        }
    }
    insert(table, made)
}

/// `CreateBitmap`: 幅か高さが 0 なら標準の 1x1、負なら ERROR_INVALID_PARAMETER で NULL。他は白黒か 32 ビットの
/// ビットマップを作る (32 ビットで planes が 0 なら NULL)。
///
/// # Errors
///
/// 測っていない planes とビット数、0 のビット数に画素、多すぎる画素、読めない画素、ハンドルが尽きたとき。
pub fn create_bitmap(making: Making<'_>, (width, height, planes, bits, data): (Extent, Extent, Number, Number, Va)) -> Result<Answer, Halt> {
    let size = match extent(Size { width: width.0.cast_unsigned(), height: height.0.cast_unsigned() }) {
        Extents::Stock => return Ok(Answer::new(making.table.default_bitmap().0)),
        Extents::Negative => return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)),
        Extents::Made(size) => size,
    };
    if bits.0 == 0 && data.get() != 0 {
        return Err(refused(Gdi32Case::OtherBitmapDepth));
    }
    match format_of(Shape { planes: planes.0, bits: bits.0 }).map_err(|_| refused(Gdi32Case::OtherBitmapDepth))? {
        Some(cells) => from_rows(making, format_kind(cells), size, Source { data: data.get(), stride: row_bytes(cells, size.width) }),
        None => Ok(Answer::new(0)),
    }
}

/// `CreateBitmapIndirect`: 読めない BITMAP は bmBitsPixel の番地の access violation。行の幅が合わないか planes が 0 か
/// 大きさが負なら ERROR_INVALID_PARAMETER で NULL。型は見ない。
///
/// # Errors
///
/// [`create_bitmap`] と同じ。
pub fn create_bitmap_indirect(mut making: Making<'_>, (bitmap,): (Va,)) -> Result<Answer, Halt> {
    let bits = u32::from(u16::from_le_bytes(making.guest.read::<2>(bitmap.wrapping_add(BITS_PIXEL))?));
    let bytes = refuse_fault(making.guest.read_vec(bitmap, BITMAP_LEN), Gdi32Case::UnreadablePixels)?;
    let Fields { size: Size { width, height }, stride, planes, data } = Fields::read(&bytes);
    let size = extent(Size { width, height });
    if planes == 0 || size == Extents::Negative || !whole_rows(Row { stride, width, bits }) {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    let Extents::Made(size) = size else { return Ok(Answer::new(making.table.default_bitmap().0)) };
    if bits == 0 {
        return if data == 0 { Err(refused(Gdi32Case::OtherBitmapDepth)) } else { Ok(Answer::new(0)) };
    }
    match format_of(Shape { planes, bits }).map_err(|_| refused(Gdi32Case::OtherBitmapDepth))? {
        Some(cells) => from_rows(making, format_kind(cells), size, Source { data, stride }),
        None => Ok(Answer::new(0)),
    }
}

/// DC `dc` と互換のビットマップの形式。DC でなければ `None`。画面とウィンドウと 32 ビットの装置のビットマップを選んだ
/// DC は 32 ビット、既定のビットマップと白黒のビットマップを選んだ DC は白黒。
///
/// # Errors
///
/// DIB セクションを選んだ DC (Windows では DIB セクションになる)。
fn compatible(table: &dyn Table, dc: Hgdi) -> Result<Option<Format>, Halt> {
    let Some(surface) = table.surface(dc) else { return Ok(None) };
    let bitmap = match surface {
        Surface::Screen | Surface::Window(_) | Surface::Frame(_) => return Ok(Some(Format::Screen)),
        Surface::Bitmap(bitmap) => bitmap,
    };
    match table.bitmap(bitmap) {
        Some(Bitmap::Device(device)) => Ok(Some(device.format)),
        Some(Bitmap::Artwork(_)) => Ok(Some(Format::Screen)),
        Some(Bitmap::Dib(_)) => Err(refused(Gdi32Case::CompatibleBitmapOfDibDc)),
        Some(Bitmap::Default) | None => Ok(Some(Format::Mono)),
    }
}

/// `CreateCompatibleBitmap`: DC でなければ NULL。幅か高さが 0 なら標準の 1x1、負なら NULL。他は DC と互換の形式の、
/// 全ての画素が 0 のビットマップ。最後のエラーは変えない。
///
/// # Errors
///
/// DIB セクションを選んだメモリ DC、多すぎる画素、ハンドルが尽きたとき。
pub fn create_compatible_bitmap(making: Making<'_>, (dc, width, height): (Hdc, Extent, Extent)) -> Result<Answer, Halt> {
    let Making { table, .. } = making;
    let Some(format) = compatible(table, Hgdi(dc.0))? else { return Ok(Answer::new(0)) };
    match extent(Size { width: width.0.cast_unsigned(), height: height.0.cast_unsigned() }) {
        Extents::Stock => Ok(Answer::new(table.default_bitmap().0)),
        Extents::Negative => Ok(Answer::new(0)),
        Extents::Made(size) => {
            let made = blank(format, size)?;
            insert(table, made)
        }
    }
}

/// `CreateDiscardableBitmap`: CreateCompatibleBitmap と同じ。
///
/// # Errors
///
/// [`create_compatible_bitmap`] と同じ。
pub fn create_discardable_bitmap(making: Making<'_>, args: (Hdc, Extent, Extent)) -> Result<Answer, Halt> {
    create_compatible_bitmap(making, args)
}
