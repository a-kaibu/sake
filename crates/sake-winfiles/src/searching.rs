//! ファイルの検索 (`FindFirstFileA`・`FindFirstFileExA`・`FindNextFileA`・`FindClose` と W 版)。
//!
//! 全て Windows 実機 (guest/findfile.golden) で測った規則:
//! - 名前の最後の部分は型紙 (`*`・`?` を NT の型紙にした DOS の決まり。[`crate::path::matches`])。根でない
//!   ディレクトリは `.`・`..` が先、その後は NTFS の名前の順 (大文字にして比べる)。名前は置かれた綴りのまま。
//! - 見つかれば WIN32_FIND_DATAA を書いて検索のハンドルを返し、最後のエラーは変えない。属性はファイルが
//!   FILE_ATTRIBUTE_ARCHIVE (FILE_ATTRIBUTE_TEMPORARY で作ったものはそれも)、ディレクトリ (`.`・`..` も) が
//!   FILE_ATTRIBUTE_DIRECTORY (sake の記憶域は属性を持たない。GetFileAttributesA と同じ)。8.3 の別名は空 (CI の実機は
//!   8.3 の名前を作らない)。dwReserved0 は実機が決まった値を書かないので 0。三つの時刻は [`crate::stamps`] が実行の間だけ
//!   覚えるもの (実機で作ったばかりのファイルの時刻は今から 1 分の内で、作った時刻が書いた時刻と触った時刻より後でない)。
//! - 失敗は INVALID_HANDLE_VALUE で何も書かない: 無いファイル・合うものが無い型紙は ERROR_FILE_NOT_FOUND、無い
//!   ディレクトリは ERROR_PATH_NOT_FOUND、空の名前は ERROR_PATH_NOT_FOUND、区切りで終わる名前は ERROR_INVALID_PARAMETER。
//! - FindNextFileA は次を書いて TRUE (最後のエラーは変えない)、終わりは何も書かずに FALSE と ERROR_NO_MORE_FILES (何度でも)。
//! - FindClose は TRUE (最後のエラーは変えない)、閉じたハンドルをもう一度閉じると FALSE と ERROR_NOACCESS。
//!
//! W 版 (guest/findfilew.golden) は名前が UTF-16 の他は同じで、ANSI のコードページに無い文字の名前もそのまま返す。検索の
//! ハンドルは A 版と W 版で同じもので、名前は返すときに頼まれた形にする。W 版は予約の二つの欄に触れない。
//!
//! 名前と別名は 0 までを書き、その後ろのバイトには触れない (guest/findex.golden の touched)。
//!
//! 測っていない使い方 (ファイルの中を探す道筋、閉じたハンドルの FindNextFileA、検索のハンドルでない値) は止まる。

pub mod finds;
pub mod matching;
#[cfg(kani)]
mod proofs;
pub mod sole;
#[cfg(test)]
mod tests;

use std::collections::VecDeque;

use sake_host::{HostPath, Listed, StorageError};
use sake_kernel32_core::cases::Kernel32Case;
use sake_winapi::encoding::Encoding;
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::counts::{Cells, Halves32, Quad};
use sake_kernel32_core::memory::regions::At as Offset;
use sake_text::Wtf8;
use sake_winapi::args::{Flags, Handle, Number};
use sake_winapi::error::{INVALID_HANDLE_VALUE, WinError};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, refuse_fault};

use self::finds::{Finds, Found, HANDLE_STEP};
use self::matching::matching;
use crate::changing::Changing;
use crate::path::encode_name;

const TRUE: u32 = 1;
const FALSE: u32 = 0;

/// 検索する関数の触る所。
pub trait Searching: Changing {
    /// ディレクトリの中の一覧。
    ///
    /// # Errors
    /// 記憶域の失敗。
    fn list(&mut self, dir: &HostPath) -> Result<Vec<Listed>, StorageError>;

    /// 開いている検索の表。
    fn finds(&mut self) -> &mut Finds;
}

fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// WIN32_FIND_DATA の名前の位置 (属性・三つの時刻・長さ・予約の後)。
const NAMES_AT: u32 = 44;

/// WIN32_FIND_DATAA・WIN32_FIND_DATAW の cFileName の文字の数 (終わりの 0 を含む)。
const NAME_LEN: usize = 260;

/// WIN32_FIND_DATAA の cAlternateFileName の位置。
const ALTERNATE_AT_A: u32 = NAMES_AT + 260;

/// WIN32_FIND_DATAW の cAlternateFileName の位置。
const ALTERNATE_AT_W: u32 = NAMES_AT + 2 * 260;

/// 0 で終わる名前 (cFileName に書くバイト) と、空の別名 (cAlternateFileName に書くバイト)。どちらの欄の残りにも
/// Windows は触れない (guest/findex.golden の touched)。
fn name_fields(name: &Wtf8, chars: Encoding, code_page: CodePage) -> Result<(Vec<u8>, &'static [u8]), Kernel32Case> {
    let (mut bytes, end): (Vec<u8>, &'static [u8]) = match chars {
        Encoding::Ansi => (encode_name(name, code_page).map_err(|_| Kernel32Case::NameNotAnsi)?, &[0]),
        Encoding::Wide => (name.to_units().iter().flat_map(|unit| unit.to_le_bytes()).collect(), &[0, 0]),
    };
    if bytes.len() >= (Cells { count: NAME_LEN, width: end.len() }).bytes() {
        return Err(Kernel32Case::NameTooLong);
    }
    bytes.extend_from_slice(end);
    Ok((bytes, end))
}

/// 見つけた一つを WIN32_FIND_DATAA か WIN32_FIND_DATAW にして `out` へ書く。
fn write_found(state: &mut dyn Searching, chars: Encoding, out: Va, found: &Found) -> Result<(), Halt> {
    let (name, alternate) = name_fields(&found.name, chars, state.code_page()).map_err(refused)?;
    let Halves32 { low, high } = Quad(found.len).halves();
    let mut bytes = smallvec::SmallVec::<[u8; 0x200]>::new();
    bytes.extend_from_slice(&found.attributes.to_le_bytes());
    for time in [found.stamp.created, found.stamp.accessed, found.stamp.written] {
        bytes.extend_from_slice(&time.to_le_bytes());
    }
    for word in [high, low] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    let at = |offset: u32| Va::new(Offset { base: out.get(), offset }.address());
    let alternate_at = match chars {
        Encoding::Ansi => {
            bytes.extend_from_slice(&[0; 8]);
            bytes.extend_from_slice(&name);
            ALTERNATE_AT_A
        }
        Encoding::Wide => ALTERNATE_AT_W,
    };
    let wide_name = match chars {
        Encoding::Ansi => None,
        Encoding::Wide => Some((at(NAMES_AT), name.as_slice())),
    };
    for (to, part) in core::iter::once((out, bytes.as_slice())).chain(wide_name).chain([(at(alternate_at), alternate)]) {
        refuse_fault(state.guest().write(to, part), Kernel32Case::UnwritableOut)?;
    }
    Ok(())
}

/// FindFirstFile の手順。最初を書けてから検索のハンドルを渡す。
fn find_first(state: &mut dyn Searching, chars: Encoding, name: Va, data: Va) -> Result<Answer, Halt> {
    let mut found: VecDeque<Found> = match matching(state, chars, name)? {
        Ok(found) => found.into(),
        Err(error) => return Ok(Answer::fail(error, INVALID_HANDLE_VALUE)),
    };
    let Some(first) = found.pop_front() else {
        return Ok(Answer::fail(WinError::FILE_NOT_FOUND, INVALID_HANDLE_VALUE));
    };
    let handle = state.finds().next;
    let next = handle.checked_add(HANDLE_STEP).ok_or_else(|| refused(Kernel32Case::ExhaustedFindHandle))?;
    write_found(state, chars, data, &first)?;
    let finds = state.finds();
    finds.next = next;
    finds.open.insert(handle, found);
    Ok(Answer::new(handle))
}

/// FindNextFile の手順。
fn find_next(state: &mut dyn Searching, chars: Encoding, handle: Handle, data: Va) -> Result<Answer, Halt> {
    let Some(rest) = state.finds().open.get_mut(&handle.0) else {
        return Err(refused(Kernel32Case::NotOpenFindHandle));
    };
    let Some(next) = rest.pop_front() else {
        return Ok(Answer::fail(WinError::NO_MORE_FILES, FALSE));
    };
    write_found(state, chars, data, &next)?;
    Ok(Answer::new(TRUE))
}

/// 一覧の先頭に置く `.` と `..` の数。根のディレクトリは 0 (Windows 実機 guest/rootfind.golden)、他は 2
/// (guest/findfile.golden)。
#[must_use]
pub const fn dot_entries(root: bool) -> usize {
    if root { 0 } else { 2 }
}

/// FindFirstFileEx の返す面・探し方・絞り込み・旗の扱い。返す面が FindExInfoStandard (0) か FindExInfoBasic (1) なら真、
/// 他は偽 (ERROR_INVALID_PARAMETER)。
///
/// # Errors
/// 絞り込みがあるか、測っていない探し方 (0・1 の他) と旗 (0・FIND_FIRST_EX_LARGE_FETCH の他)。
const fn ex_level(level: u32, search: u32, filter: u32, flags: u32) -> Result<bool, Kernel32Case> {
    match (search, filter, flags) {
        (0 | 1, 0, 0 | 2) => Ok(level < 2),
        _ => Err(Kernel32Case::FindExOptions),
    }
}

/// FindFirstFileEx の引数: 名前・返す面・結果・探し方・絞り込み・旗。
pub type FindExArgs = (Va, Number, Va, Number, Va, Flags);

/// FindFirstFileEx の手順。sake の別名はいつも空なので、別名を尋ねない FindExInfoBasic も同じ中身になる。
fn find_first_ex(state: &mut dyn Searching, chars: Encoding, (name, level, data, search, filter, flags): FindExArgs) -> Result<Answer, Halt> {
    if ex_level(level.0, search.0, filter.get(), flags.0).map_err(refused)? {
        find_first(state, chars, name, data)
    } else {
        Ok(Answer::fail(WinError::INVALID_PARAMETER, INVALID_HANDLE_VALUE))
    }
}

/// `FindFirstFileA`。
///
/// # Errors
/// NULL と長すぎる名前、ファイルの中を探す道筋、書けない出力先、記憶域の失敗。読めなければ [`Halt::Fault`]。
pub fn find_first_file_a(state: &mut dyn Searching, (name, data): (Va, Va)) -> Result<Answer, Halt> {
    find_first(state, Encoding::Ansi, name, data)
}

/// `FindFirstFileW`。
///
/// # Errors
/// [`find_first_file_a`] と同じ。
pub fn find_first_file_w(state: &mut dyn Searching, (name, data): (Va, Va)) -> Result<Answer, Halt> {
    find_first(state, Encoding::Wide, name, data)
}

/// `FindFirstFileExA`。
///
/// # Errors
/// [`ex_level`] と [`find_first_file_a`] の拒むもの。
pub fn find_first_file_ex_a(state: &mut dyn Searching, args: FindExArgs) -> Result<Answer, Halt> {
    find_first_ex(state, Encoding::Ansi, args)
}

/// `FindFirstFileExW`。
///
/// # Errors
/// [`find_first_file_ex_a`] と同じ。
pub fn find_first_file_ex_w(state: &mut dyn Searching, args: FindExArgs) -> Result<Answer, Halt> {
    find_first_ex(state, Encoding::Wide, args)
}

/// `FindNextFileA`。
///
/// # Errors
/// 開いている検索のハンドルでない値と、書けない出力先。
pub fn find_next_file_a(state: &mut dyn Searching, (handle, data): (Handle, Va)) -> Result<Answer, Halt> {
    find_next(state, Encoding::Ansi, handle, data)
}

/// `FindNextFileW`。
///
/// # Errors
/// [`find_next_file_a`] と同じ。
pub fn find_next_file_w(state: &mut dyn Searching, (handle, data): (Handle, Va)) -> Result<Answer, Halt> {
    find_next(state, Encoding::Wide, handle, data)
}

/// `FindClose`。開いている検索なら閉じて TRUE、閉じたハンドルは ERROR_NOACCESS、INVALID_HANDLE_VALUE は
/// ERROR_INVALID_HANDLE。
///
/// # Errors
/// 渡したことのない値。
pub fn find_close(state: &mut dyn Searching, (handle,): (Handle,)) -> Result<Answer, Halt> {
    if handle.0 == INVALID_HANDLE_VALUE {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, FALSE));
    }
    if state.finds().open.remove(&handle.0).is_some() {
        return Ok(Answer::new(TRUE));
    }
    if state.finds().closed(handle.0) {
        return Ok(Answer::fail(WinError::CLOSED_FIND, FALSE));
    }
    Err(refused(Kernel32Case::UnknownValue))
}
