//! 鍵を答える方法と、鍵を読む読み手の方法。

use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{BAD_KEY, key_of, read_key};
use crate::cases::DwriteCase;
use crate::fonts::FontRow;
use crate::format::Room;
use crate::strings::{SHORT_BUFFER, counted, name_written};

/// S_OK。
const S_OK: u32 = 0;
/// 一度に読む鍵のバイト数。
const CHUNK: usize = 0x1000;

/// オブジェクトの表の、書体のファイルと読み手の引き方。
pub trait Table {
    /// ポインタ `this` の書体のファイルの鍵の区画と行。
    fn file(&self, this: ComObject) -> Option<(u32, &'static FontRow)>;
    /// ポインタ `this` が読み手か。
    fn loader(&self, this: ComObject) -> bool;
}

/// 方法が借りる、オブジェクトの表と呼び出し元のメモリ。
pub struct Files<'a> {
    /// オブジェクトの表。
    pub table: &'a dyn Table,
    /// 呼び出し元のメモリ。
    pub guest: Guest<'a>,
}

fn not_object() -> Halt {
    Halt::Refused(DwriteCase::NotObject.into())
}

/// 読み手 `this` に渡された `size` バイトの鍵を読む。
///
/// # 契約
/// - 拒む: 読み手でないポインタは扱わない使い方。読めない番地は access violation
/// - 後: 読めた鍵の時刻と道筋。鍵の形でなければ `None` @test(super::tests::a_key_is_read_back_from_memory) @test(sake::guests dwkey::the_default_host_matches_windows)
fn given_key(files: &mut Files<'_>, this: ComObject, (key, DataLength(size)): (Va, DataLength)) -> Result<Option<(u64, Vec<u16>)>, Halt> {
    if !files.table.loader(this) {
        return Err(not_object());
    }
    let size = usize::try_from(size).map_err(|_| Halt::Refused(DwriteCase::LongString.into()))?;
    let mut bytes = Vec::new();
    while bytes.len() < size {
        let start = bytes.len();
        bytes.resize(size.min(start.saturating_add(CHUNK)), 0);
        let at = key.get().wrapping_add(counted(start)?);
        let Some(rest) = bytes.get_mut(start..) else { break };
        files.guest.read_into(Va::new(at), rest)?;
    }
    Ok(read_key(&bytes))
}

/// IDWriteFontFile::GetReferenceKey。
///
/// # Errors
/// 書体のファイルでないポインタ。書けない出力先。
///
/// # 契約
/// - 後: 鍵の区画の番地と、鍵の大きさを書いて S_OK @test(super::tests::a_key_is_read_back_from_memory) @test(sake::guests dwobj::the_default_host_matches_windows)
pub fn get_reference_key(mut files: Files<'_>, (this, out, size): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let (key, row) = files.table.file(this).ok_or_else(not_object)?;
    let length = counted(key_of(0, row.path).len())?;
    files.guest.write(out, &key.to_le_bytes())?;
    files.guest.write(size, &length.to_le_bytes())?;
    Ok(Answer::new(S_OK))
}

/// IDWriteLocalFontFileLoader::GetFilePathLengthFromKey。
///
/// # Errors
/// 読み手でないポインタ。読めない鍵の番地と書けない出力先。
///
/// # 契約
/// - 後: 道筋の長さを書いて S_OK。読めない形の鍵は 0xFFFFFFFF を書いて失敗 @test(super::tests::a_key_is_read_back_from_memory) @test(sake::guests dwkey::the_default_host_matches_windows)
pub fn get_file_path_length_from_key(mut files: Files<'_>, (this, key, size, out): (ComObject, Va, DataLength, Va)) -> Result<Answer, Halt> {
    let (length, result) = match given_key(&mut files, this, (key, size))? {
        Some((_, path)) => (counted(path.len())?, S_OK),
        None => (u32::MAX, BAD_KEY),
    };
    files.guest.write(out, &length.to_le_bytes())?;
    Ok(Answer::new(result))
}

/// IDWriteLocalFontFileLoader::GetFilePathFromKey。
///
/// # Errors
/// 読み手でないポインタ。NULL の入れ物。読めない鍵の番地と書けない入れ物。
///
/// # 契約
/// - 後: 道筋を写して S_OK。読めない形の鍵は 0 を書いて失敗、入れ物が道筋と 0 に足りなければ 0 を書いて HRESULT_FROM_WIN32(ERROR_INSUFFICIENT_BUFFER) @test(super::tests::a_key_is_read_back_from_memory) @test(sake::guests dwkey::the_default_host_matches_windows)
pub fn get_file_path_from_key(mut files: Files<'_>, (this, key, size, out, room): (ComObject, Va, DataLength, Va, DataLength)) -> Result<Answer, Halt> {
    let Some((_, path)) = given_key(&mut files, this, (key, size))? else {
        files.guest.write(out, &[0; 2])?;
        return Ok(Answer::new(BAD_KEY));
    };
    if room.0 != 0 && room.0 <= counted(path.len())? {
        files.guest.write(out, &[0; 2])?;
        return Ok(Answer::new(SHORT_BUFFER));
    }
    if out.get() == 0 {
        return Err(Halt::Refused(DwriteCase::NullNameBuffer.into()));
    }
    name_written(&mut files.guest, path, (out, Room(room.0)))
}

/// IDWriteLocalFontFileLoader::GetLastWriteTimeFromKey。
///
/// # Errors
/// 読み手でないポインタ。読めない鍵の番地と書けない出力先。
///
/// # 契約
/// - 後: 鍵の時刻を書いて S_OK。読めない形の鍵は何も書かずに失敗 @test(super::tests::a_key_is_read_back_from_memory) @test(sake::guests dwkey::the_default_host_matches_windows)
pub fn get_last_write_time_from_key(mut files: Files<'_>, (this, key, size, out): (ComObject, Va, DataLength, Va)) -> Result<Answer, Halt> {
    let Some((time, _)) = given_key(&mut files, this, (key, size))? else { return Ok(Answer::new(BAD_KEY)) };
    files.guest.write(out, &time.to_le_bytes())?;
    Ok(Answer::new(S_OK))
}
