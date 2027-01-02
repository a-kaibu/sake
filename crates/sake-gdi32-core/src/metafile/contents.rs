//! バイト列から作る拡張メタファイルと、その説明・パレット・写し (guest/emfbytes.golden)。

use sake_kernel32_core::codepage::{self, CodePage};
use sake_num::{Clamped, host_len};
use sake_winapi::args::{Capacity, DataLength};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::bits::Holding;
use super::calls::{Reading, Table};
use super::making::Files;
use super::{Format, Metafile};
use crate::cases::Gdi32Case;
use crate::dc::Hgdi;

#[cfg(test)]
mod tests;

/// 拡張メタファイルの最も小さい見出し (バイト)。
const HEADER: usize = 88;
/// 受ける長さの上限 (16 MiB)。
const LARGEST: u32 = 0x100_0000;
/// 失敗した説明とパレットの答え (GDI_ERROR)。
const GDI_ERROR: u32 = u32::MAX;

/// 拡張メタファイルのバイト列の読み方の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taken {
    /// 拡張メタファイルでない (最後のエラーを変えない)。
    Foreign,
    /// 見出しか、見出しの言う長さに足りない (`ERROR_INVALID_DATA`)。
    Short,
    /// 測っていない見出し。
    Unmeasured,
    /// 先頭のこの長さを持つ。
    Held(usize),
}

/// `at` から 4 バイトの数。
fn word(bytes: &[u8], at: usize) -> Option<u32> {
    let part = bytes.get(at..)?.first_chunk::<4>()?;
    Some(u32::from_le_bytes(*part))
}

/// `bytes` を拡張メタファイルとして読む。
///
/// # 契約
/// - 後: `Held` の長さは 4 の倍数で、88 以上、`bytes` の長さ以下 @test(crate::metafile::contents::tests::a_held_length_lies_within_the_bytes)
#[must_use]
pub fn taken(bytes: &[u8]) -> Taken {
    let (Some(kind), Some(size), Some(signature), Some(length)) = (word(bytes, 0), word(bytes, 4), word(bytes, 40), word(bytes, 48)) else { return Taken::Short };
    if bytes.len() < HEADER {
        return Taken::Short;
    }
    if kind != 1 || signature != u32::from_le_bytes(*b" EMF") {
        return Taken::Foreign;
    }
    let (header, length) = (host_len(size), host_len(length));
    if length > bytes.len() {
        return Taken::Short;
    }
    if header < HEADER || header > length || !length.is_multiple_of(4) {
        return Taken::Unmeasured;
    }
    Taken::Held(length)
}

/// 見出しの説明の符号の並び。説明が無ければ空。
///
/// # 契約
/// - 拒む: 見出しの言う説明がバイト列の外なら `None`
/// - 後: 見出しの数だけの符号 @test(crate::metafile::contents::tests::a_description_reads_back)
#[must_use]
pub fn description(bytes: &[u8]) -> Option<Vec<u16>> {
    let (count, at) = (host_len(word(bytes, 60)?), host_len(word(bytes, 64)?));
    if count == 0 {
        return Some(Vec::new());
    }
    let units = bytes.get(at..at.checked_add(count.checked_mul(2)?)?)?;
    Some(units.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect())
}

/// 終わりの記録の持つパレット (色ごとに 4 バイト)。見出しの色の数が 0 なら空。
///
/// # 契約
/// - 拒む: 終わりの記録が無いか、色がその記録の外なら `None`
/// - 後: 見出しの数の 4 倍の長さ @test(crate::metafile::contents::tests::a_palette_reads_back)
#[must_use]
pub fn palette(bytes: &[u8]) -> Option<&[u8]> {
    let length = host_len(word(bytes, 68)?).checked_mul(4)?;
    if length == 0 {
        return Some(&[]);
    }
    let mut at = 0_usize;
    loop {
        let (kind, size) = (word(bytes, at)?, host_len(word(bytes, at.checked_add(4)?)?));
        let record = bytes.get(at..at.checked_add(size)?)?;
        if kind == 14 {
            let from = host_len(word(record, 12)?);
            return record.get(from..from.checked_add(length)?);
        }
        if size < 8 {
            return None;
        }
        at = at.checked_add(size)?;
    }
}

/// `SetEnhMetaFileBits`。
///
/// # Errors
///
/// 受けるには長すぎる長さと、測っていない見出し。読めないバイト列は呼び手のアクセス違反。
pub fn set_enh_meta_file_bits(mut lent: Holding<'_>, (size, data): (DataLength, Va)) -> Result<Answer, Halt> {
    if size.0 > LARGEST {
        return Err(Halt::Refused(Gdi32Case::MetafileBits.into()));
    }
    let mut bytes = lent.guest.read_vec(data, host_len(size.0))?;
    match taken(&bytes) {
        Taken::Foreign => Ok(Answer::new(0)),
        Taken::Short => Ok(Answer::fail(WinError::INVALID_DATA, 0)),
        Taken::Unmeasured => Err(Halt::Refused(Gdi32Case::MetafileHeader.into())),
        Taken::Held(length) => {
            bytes.truncate(length);
            let held = lent.files.add_metafile(Metafile { format: Format::Enhanced, bytes }).ok_or(Halt::Exhausted(kome::Resource::Objects))?;
            Ok(Answer::new(held.0))
        }
    }
}

/// 拡張メタファイルの説明とパレットを読む関数の借りる状態。
pub struct Telling<'a> {
    /// 表とゲストのメモリ。
    pub reading: Reading<'a>,
    /// ANSI の文字コード。
    pub code_page: CodePage,
}

/// `handle` の拡張メタファイルのバイト列。
fn enhanced(table: &dyn Table, handle: Hgdi) -> Option<&[u8]> {
    table.metafile(handle).filter(|held| held.format == Format::Enhanced).map(|held| held.bytes.as_slice())
}

/// `handle` の拡張メタファイルの説明。拡張メタファイルのハンドルでなければ `None`。
fn told(table: &dyn Table, handle: Hgdi) -> Result<Option<Vec<u16>>, Halt> {
    let Some(bytes) = enhanced(table, handle) else { return Ok(None) };
    description(bytes).ok_or(Halt::Refused(Gdi32Case::MetafileHeader.into())).map(Some)
}

/// `GetEnhMetaFileDescriptionW`: 入れ物へ、終わりの NUL を足さずに入るだけ写して、その数を返す。NULL の入れ物は全部の数。
///
/// # Errors
///
/// 見出しの外を指す説明。書けない入れ物は呼び手のアクセス違反。
pub fn get_enh_meta_file_description_w(lent: Telling<'_>, (handle, count, out): (Hgdi, Capacity, Va)) -> Result<Answer, Halt> {
    let Reading { table, mut guest } = lent.reading;
    let Some(units) = told(table, handle)? else { return Ok(Answer::fail(WinError::INVALID_HANDLE, GDI_ERROR)) };
    if out.get() == 0 {
        return Ok(Answer::new(Clamped::clamped(units.len())));
    }
    let copied = units.len().min(host_len(count.0));
    let narrow: Vec<u8> = units.iter().take(copied).flat_map(|unit| unit.to_le_bytes()).collect();
    guest.write(out, &narrow)?;
    Ok(Answer::new(Clamped::clamped(copied)))
}

/// `GetEnhMetaFileDescriptionA`: ANSI へ直して写す。入れ物が 0 か NULL なら全部のバイト数。短い入れ物は入るだけ書いて
/// ERROR_INSUFFICIENT_BUFFER で GDI_ERROR。
///
/// # Errors
///
/// 見出しの外を指す説明、直せない文字、2 バイト文字のある説明を短い入れ物へ写すこと (切れ目を測っていない)。
pub fn get_enh_meta_file_description_a(lent: Telling<'_>, (handle, count, out): (Hgdi, Capacity, Va)) -> Result<Answer, Halt> {
    let Reading { table, mut guest } = lent.reading;
    let Some(units) = told(table, handle)? else { return Ok(Answer::fail(WinError::INVALID_HANDLE, GDI_ERROR)) };
    let narrow = codepage::ansi(&units, lent.code_page).ok_or(Halt::Refused(Gdi32Case::MetafileDescription.into()))?;
    let room = host_len(count.0);
    if out.get() == 0 || room == 0 {
        return Ok(Answer::new(Clamped::clamped(narrow.len())));
    }
    if room >= narrow.len() {
        guest.write(out, &narrow)?;
        return Ok(Answer::new(Clamped::clamped(narrow.len())));
    }
    if narrow.len() != units.len() {
        return Err(Halt::Refused(Gdi32Case::MetafileDescription.into()));
    }
    let cut = narrow.get(..room).ok_or(Halt::Refused(Gdi32Case::MetafileDescription.into()))?;
    guest.write(out, cut)?;
    Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, GDI_ERROR))
}

/// `GetEnhMetaFilePaletteEntries`: NULL の入れ物は色の数。他は入るだけ写して、その数。
///
/// # Errors
///
/// 終わりの記録に色の無いメタファイル。書けない入れ物は呼び手のアクセス違反。
pub fn get_enh_meta_file_palette_entries(lent: Reading<'_>, (handle, count, out): (Hgdi, Capacity, Va)) -> Result<Answer, Halt> {
    let Reading { table, mut guest } = lent;
    let Some(bytes) = enhanced(table, handle) else { return Ok(Answer::fail(WinError::INVALID_HANDLE, GDI_ERROR)) };
    let colors = palette(bytes).ok_or(Halt::Refused(Gdi32Case::MetafileHeader.into()))?.as_chunks::<4>().0;
    if out.get() == 0 {
        return Ok(Answer::new(Clamped::clamped(colors.len())));
    }
    let copied = colors.len().min(host_len(count.0));
    let written: Vec<u8> = colors.iter().take(copied).flatten().copied().collect();
    guest.write(out, &written)?;
    Ok(Answer::new(Clamped::clamped(copied)))
}

/// メタファイルを写す関数の使う表。
pub trait Shelf: Files + Table {}

impl<T: Files + Table> Shelf for T {}

/// メタファイルを写す関数の借りる状態。
pub struct Copying<'a> {
    /// メタファイルの表。
    pub shelf: &'a mut dyn Shelf,
}

/// 形 `format` のメタファイル `handle` と同じ中身の新しいメタファイルを作る。
fn copy(shelf: &mut dyn Shelf, (handle, name): (Hgdi, Va), format: Format) -> Result<Answer, Halt> {
    let Some(held) = shelf.metafile(handle).filter(|held| held.format == format).cloned() else {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, 0));
    };
    if name.get() != 0 {
        return Err(Halt::Refused(Gdi32Case::MetafileFile.into()));
    }
    let made = shelf.add_metafile(held).ok_or(Halt::Exhausted(kome::Resource::Objects))?;
    Ok(Answer::new(made.0))
}

/// `CopyEnhMetaFileA` と `CopyEnhMetaFileW` のメモリへの写し。
///
/// # Errors
///
/// ファイルの名前 (扱っていない)。
pub fn copy_enh_meta_file(lent: Copying<'_>, args: (Hgdi, Va)) -> Result<Answer, Halt> {
    copy(lent.shelf, args, Format::Enhanced)
}

/// `CopyMetaFileW` のメモリへの写し。
///
/// # Errors
///
/// ファイルの名前 (扱っていない)。
pub fn copy_meta_file(lent: Copying<'_>, args: (Hgdi, Va)) -> Result<Answer, Halt> {
    copy(lent.shelf, args, Format::Windows)
}

