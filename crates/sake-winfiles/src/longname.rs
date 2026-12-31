//! 道筋の名前の長い形と短い形 (kernel32 の `GetLongPathNameA`・`GetLongPathNameW`・`GetShortPathNameA`・`GetShortPathNameW`)。
//!
//! Windows 実機 (guest/searchpath.golden の long・short) で測った。短い名前 (8.3 の別名) を作らないディスクなので:
//! - どちらも、在るファイルかディレクトリの名前だけを答える。書いた区切り・`.`・`..`・ドライブの綴りはそのまま残る。
//! - 長い形は、8.3 の形 (点は一つまでで、前が 8 単位、後が 3 単位まで。空白や記号を含んでもよい) をした部分だけを記憶域の綴りに直す。8.3 の形でない部分は、書いた大文字と小文字のまま残る。
//! - 短い形は、書いた名前のまま。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_host::HostPath;
use sake_kernel32_core::cases::Kernel32Case;
use sake_winapi::encoding::Encoding;
use sake_num::{Absent, OrAbsent as _};
use sake_text::{Wide, Wtf8};
use sake_winapi::args::DataLength;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::directories::{Out, write_name};
use crate::path::{COLON, DOT, PathError, encode_units, ending_of, resolve_wide, separator, terminated};
use crate::volume::{Volumes, read_text};

/// 長い名前と短い名前の関数の触る所。
pub trait LongNames: Volumes {
    /// ディレクトリ `dir` の中の名前 (置かれた綴り)。
    ///
    /// # Errors
    ///
    /// 記憶域の失敗は [`Halt::Storage`]。
    fn names(&mut self, dir: &HostPath) -> Result<Vec<Wtf8>, Halt>;
}

/// 答える名前の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form {
    /// 長い形。
    Long,
    /// 短い形。
    Short,
}

/// 名前の部分 `name` が 8.3 の形か。
///
/// # 契約
/// - 後: 8 単位までの空でない名前だけか、それに点と 3 単位までの空でない拡張子が続けば真 (点は一つまで。文字の種類は見ない) @kani(short_name_shapes) @test(sake::guests searchpath::the_default_host_matches_windows)
fn short_shaped(name: &[u16]) -> bool {
    let mut base = 0_usize;
    let mut extension = None;
    for &unit in name.iter().take(13) {
        if unit == DOT {
            if extension.is_some() {
                return false;
            }
            extension = Some(0_usize);
        } else {
            match extension.as_mut() {
                Some(count) => *count = count.saturating_add(1),
                None => base = base.saturating_add(1),
            }
        }
    }
    name.len() <= 12 && matches!(base, 1..=8) && extension.is_none_or(|count| matches!(count, 1..=3))
}

/// ディレクトリ `dir` の中の、大文字と小文字を除いて `name` と同じ名前の記憶域の綴り (無ければ `name` のまま)。
///
/// # 契約
/// - 拒む: 記憶域の一覧の失敗は [`Halt::Storage`]
/// - 後: 記憶域に置かれた綴り @test(the_long_form_takes_the_stored_spelling)
///
/// # Errors
/// 上の拒むもの。
pub fn stored_name(state: &mut dyn LongNames, dir: &HostPath, name: &Wtf8) -> Result<Wtf8, Halt> {
    let wanted = HostPath::new(vec![name.clone()]).folded();
    let listed = state.names(dir)?;
    Ok(listed.into_iter().find(|entry| HostPath::new(vec![entry.clone()]).folded() == wanted).absent_with(Absent::NotFound, || name.clone()))
}

/// 在る名前 `name` の長い形。
///
/// # 契約
/// - 拒む: 記憶域の失敗は [`Halt::Storage`]
/// - 後: 区切り・`.`・`..`・ドライブと 8.3 の形でない部分は書いたまま、8.3 の形の部分は記憶域の綴り @test(sake::guests searchpath::the_default_host_matches_windows)
/// - 失敗: 変えうる state — 記憶域の失敗
fn long_name(state: &mut dyn LongNames, name: &[u16]) -> Result<Vec<u16>, Halt> {
    let drive = if name.get(1) == Some(&COLON) { 2 } else { 0 };
    let mut out = name.get(..drive).absent_default(Absent::PastEnd).to_vec();
    let rest = name.get(drive..).absent_default(Absent::PastEnd);
    let rooted = rest.first().is_some_and(|unit| separator(*unit));
    let mut dir: Vec<Wtf8> = if rooted { Vec::new() } else { state.current_dir().parts().to_vec() };
    let mut left = rest;
    while !left.is_empty() {
        let length = left.iter().take_while(|unit| !separator(**unit)).count();
        let (part, after) = left.split_at_checked(length).absent(Absent::PastEnd, (left, &[]));
        let (ending, next) = after.split_at_checked(1).absent(Absent::PastEnd, (&[], &[]));
        left = next;
        if part == [DOT, DOT] {
            dir.pop();
            out.extend_from_slice(part);
        } else if part.is_empty() || part == [DOT] {
            out.extend_from_slice(part);
        } else {
            let written = Wtf8::from_units(part);
            let shown = if short_shaped(part) { stored_name(state, &HostPath::new(dir.clone()), &written)? } else { written };
            out.extend(shown.to_units());
            dir.push(shown);
        }
        out.extend_from_slice(ending);
    }
    Ok(out)
}

/// 名前 `name` の `form` の形を入れ物へ書く手順。
///
/// # 契約
/// - 拒む: [`read_text`]・[`resolve_wide`]・[`Volumes::kind_of`]・[`write_name`] の拒むもの
/// - 後: NULL の名前は 0 と ERROR_INVALID_PARAMETER、使えない名前と無い名前はそのエラーで 0 (無いドライブは ERROR_PATH_NOT_FOUND)。在れば [`write_name`] で形の名前を書く @test(sake::guests searchpath::the_default_host_matches_windows)
fn answer(state: &mut dyn LongNames, chars: Encoding, form: Form, (name, buffer, size): (Va, Va, DataLength)) -> Result<Answer, Halt> {
    if name.get() == 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    let text = Wide::new(read_text(state, name, chars)?);
    let path = match resolve_wide(&text, state.current_dir()) {
        Ok(path) => path,
        Err(PathError::Guest(error)) => return Ok(Answer::fail(error, 0)),
        Err(PathError::Unsupported(Kernel32Case::DriveOtherThanC)) => return Ok(Answer::fail(WinError::PATH_NOT_FOUND, 0)),
        Err(PathError::Unsupported(case)) => return Err(Halt::Refused(case.into())),
    };
    if let Err(error) = state.kind_of(&path, ending_of(text.units()))? {
        return Ok(Answer::fail(error, 0));
    }
    let shown = match form {
        Form::Long => Wide::new(long_name(state, text.units())?),
        Form::Short => text,
    };
    let (bytes, length) = match chars {
        Encoding::Wide => (terminated(shown.units()), shown.units().len()),
        Encoding::Ansi => {
            let mut bytes = encode_units(shown.units(), state.code_page()).map_err(|error| match error {
                PathError::Unsupported(case) => Halt::Refused(case.into()),
                PathError::Guest(_) => Halt::Refused(Kernel32Case::InvalidName.into()),
            })?;
            let length = bytes.len();
            bytes.push(0);
            (bytes, length)
        }
    };
    write_name(state.guest(), Out { buffer, size: size.0 }, length, &bytes)
}

/// `GetLongPathNameA(name, buffer, size)`。
///
/// # Errors
/// 読めない名前、書けない入れ物、記憶域の失敗。
pub fn get_long_path_name_a(state: &mut dyn LongNames, args: (Va, Va, DataLength)) -> Result<Answer, Halt> {
    answer(state, Encoding::Ansi, Form::Long, args)
}

/// `GetLongPathNameW(name, buffer, size)`。
///
/// # Errors
/// 読めない名前、書けない入れ物、記憶域の失敗。
pub fn get_long_path_name_w(state: &mut dyn LongNames, args: (Va, Va, DataLength)) -> Result<Answer, Halt> {
    answer(state, Encoding::Wide, Form::Long, args)
}

/// `GetShortPathNameA(name, buffer, size)`。
///
/// # Errors
/// 読めない名前、書けない入れ物、記憶域の失敗。
pub fn get_short_path_name_a(state: &mut dyn LongNames, args: (Va, Va, DataLength)) -> Result<Answer, Halt> {
    answer(state, Encoding::Ansi, Form::Short, args)
}

/// `GetShortPathNameW(name, buffer, size)`。
///
/// # Errors
/// 読めない名前、書けない入れ物、記憶域の失敗。
pub fn get_short_path_name_w(state: &mut dyn LongNames, args: (Va, Va, DataLength)) -> Result<Answer, Halt> {
    answer(state, Encoding::Wide, Form::Short, args)
}
