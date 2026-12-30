//! 閉じたメタファイルを読む関数: `GetMetaFileBitsEx`・`GetEnhMetaFileBits`・`GetEnhMetaFileHeader`。

use sake_num::{Clamped, host_len};
use sake_winapi::args::DataLength;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{Format, Metafile, header_copy, header_size};
use crate::cases::Gdi32Case;
use crate::dc::Hgdi;

#[cfg(test)]
mod tests;

/// 閉じたメタファイルの表。
pub trait Table {
    /// ハンドルの指す閉じたメタファイル。ほかは `None`。
    fn metafile(&self, handle: Hgdi) -> Option<&Metafile>;
}

/// メタファイルを読む関数の借りる状態。
pub struct Reading<'a> {
    /// 閉じたメタファイルの表。
    pub table: &'a mut dyn Table,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 形 `format` のメタファイル `handle` のバイト列。
fn bytes_of(table: &dyn Table, handle: Hgdi, format: Format) -> Option<&[u8]> {
    table.metafile(handle).filter(|held| held.format == format).map(|held| held.bytes.as_slice())
}

/// NULL の入れ物なら大きさ、短い入れ物なら `short` のエラー (無ければ最後のエラーを変えない)、他は写して大きさ。
fn copy_bits(lent: Reading<'_>, (handle, size, out): (Hgdi, DataLength, Va), format: Format, short: Option<WinError>) -> Result<Answer, Halt> {
    let Reading { table, mut guest } = lent;
    let Some(bytes) = bytes_of(table, handle, format) else {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, 0));
    };
    let length = Clamped::clamped(bytes.len());
    if out.get() == 0 {
        return Ok(Answer::new(length));
    }
    if host_len(size.0) < bytes.len() {
        return Ok(match short {
            Some(error) => Answer::fail(error, 0),
            None => Answer::new(0),
        });
    }
    guest.write(out, bytes)?;
    Ok(Answer::new(length))
}

/// `GetMetaFileBitsEx`: WMF を写す。WMF でなければ ERROR_INVALID_HANDLE で 0。
///
/// # Errors
///
/// 書けない入れ物は呼び手のアクセス違反。
pub fn get_meta_file_bits_ex(lent: Reading<'_>, args: (Hgdi, DataLength, Va)) -> Result<Answer, Halt> {
    copy_bits(lent, args, Format::Windows, None)
}

/// `GetEnhMetaFileBits`: EMF を写す。短い入れ物は ERROR_INSUFFICIENT_BUFFER で 0、EMF でなければ
/// ERROR_INVALID_HANDLE で 0。
///
/// # Errors
///
/// 書けない入れ物は呼び手のアクセス違反。
pub fn get_enh_meta_file_bits(lent: Reading<'_>, args: (Hgdi, DataLength, Va)) -> Result<Answer, Halt> {
    copy_bits(lent, args, Format::Enhanced, Some(WinError::INSUFFICIENT_BUFFER))
}

/// `GetEnhMetaFileHeader`: NULL の入れ物は説明を含む見出しの大きさ。
///
/// 入れ物が 88 より小さければ ERROR_INSUFFICIENT_BUFFER で 0、他は 88・100・108 のうち入る最も大きい見出しを写す。
/// EMF でなければ ERROR_INVALID_HANDLE で 0。
///
/// # Errors
///
/// 測っていない見出し。書けない入れ物は呼び手のアクセス違反。
pub fn get_enh_meta_file_header(lent: Reading<'_>, (handle, size, out): (Hgdi, DataLength, Va)) -> Result<Answer, Halt> {
    let Reading { table, mut guest } = lent;
    let Some(bytes) = bytes_of(table, handle, Format::Enhanced) else {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, 0));
    };
    if out.get() == 0 {
        let length = header_size(bytes).ok_or(Halt::Refused(Gdi32Case::MetafileHeader.into()))?;
        return Ok(Answer::new(length));
    }
    let Some(header) = header_copy(bytes, size.0) else {
        return Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, 0));
    };
    let length = Clamped::clamped(header.len());
    guest.write(out, &header)?;
    Ok(Answer::new(length))
}
