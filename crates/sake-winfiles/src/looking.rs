//! 名前の指すファイルかディレクトリを調べる (`GetFileAttributesA`・`GetFileAttributesW` と、`GetFileAttributesEx`・shlwapi の
//! `PathIsDirectory`・`PathFileExists` の元)。

pub mod stating;
#[cfg(test)]
mod tests;

use sake_host::HostPath;
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::files::attributes;
use sake_winapi::encoding::Encoding;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::info::layout::{directory_bits, file_bits};
use crate::marking::Marking;
use crate::path::{Ending, PathError};
use crate::path::reading::spelled;
use crate::volume::Kind;

/// 根の属性。
pub const ROOT_ATTRIBUTES: u32 = attributes::HIDDEN | attributes::SYSTEM | attributes::DIRECTORY;

/// INVALID_FILE_ATTRIBUTES。
const INVALID_FILE_ATTRIBUTES: u32 = 0xFFFF_FFFF;

/// 名前を調べる関数の触る所。
pub trait Looking: Marking {
    /// パイプの名前なら、その属性かエラー。パイプの名前でなければ `None`。
    ///
    /// # Errors
    /// パイプを調べるときに拒むもの。
    fn pipe_attributes(&mut self, name: Va, chars: Encoding) -> Result<Option<Result<u32, WinError>>, Halt>;
}

/// 有った名前。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    /// 記憶域の道筋。
    pub path: HostPath,
    /// ファイルかディレクトリか。
    pub kind: Kind,
    /// GetFileAttributes の答え。
    pub attributes: u32,
}

fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// A 版か W 版の名前の引数 `name` の、有るものの種類と属性。
///
/// 無いドライブと、現在のディレクトリとつないで MAX_PATH を
/// 超える名前は ERROR_PATH_NOT_FOUND (この機械には C: しか無く、GetDriveTypeA も他のドライブを無いと答える)。根は
/// 隠し・システム・ディレクトリ。無ければ ERROR_FILE_NOT_FOUND、途中が無ければ ERROR_PATH_NOT_FOUND、名前の誤りは
/// そのエラー。
///
/// # Errors
/// NULL の名前、MAX_PATH を超える引数、扱わない道筋、無い・途中が無い以外の記憶域の失敗。読めなければ [`Halt::Fault`]。
pub fn look(state: &mut dyn Marking, name: Va, chars: Encoding) -> Result<Result<Seen, WinError>, Halt> {
    let (path, ending) = match spelled(state, name, chars)? {
        Ok(read) => read,
        Err(PathError::Guest(error)) => return Ok(Err(error)),
        Err(PathError::Unsupported(Kernel32Case::DriveOtherThanC | Kernel32Case::NameOverMaxPath)) => return Ok(Err(WinError::PATH_NOT_FOUND)),
        Err(PathError::Unsupported(case)) => return Err(refused(case)),
    };
    look_at(state, path, ending)
}

/// 有る道筋 `path` (種類 `kind`) の GetFileAttributes の答え。
///
/// # 契約
/// - 後: ファイルはファイルの印、ディレクトリはディレクトリの印の属性 @test(the_bits_tell_a_folder_from_a_file) @test(sake::guests shellitem::the_default_host_matches_windows)
pub fn attribute_bits(state: &mut (impl Marking + ?Sized), path: &HostPath, kind: Kind) -> u32 {
    let marks = state.remembered(&path.folded());
    match kind {
        Kind::File => file_bits(marks),
        Kind::Directory => directory_bits(marks),
    }
}

/// 終わり方が `ending` の道筋 `path` の、有るものの種類と属性。根は隠し・システム・ディレクトリ。無いものはそのエラー。
pub(crate) fn look_at(state: &mut (impl Marking + ?Sized), path: HostPath, ending: Ending) -> Result<Result<Seen, WinError>, Halt> {
    if path.parts().is_empty() {
        return Ok(Ok(Seen { path, kind: Kind::Directory, attributes: ROOT_ATTRIBUTES }));
    }
    let kind = match state.kind_of(&path, ending)? {
        Ok(kind) => kind,
        Err(error) => return Ok(Err(error)),
    };
    let attributes = attribute_bits(state, &path, kind);
    Ok(Ok(Seen { path, kind, attributes }))
}

/// A 版か W 版の GetFileAttributes。パイプの名前はパイプの答え。無いか名前の誤りはそのエラーで
/// INVALID_FILE_ATTRIBUTES (日本語版 Windows 実機、guest/sjispath.ja-golden の attr.*)。
fn attributes(state: &mut dyn Looking, name: Va, chars: Encoding) -> Result<Answer, Halt> {
    let found = match state.pipe_attributes(name, chars)? {
        Some(pipe) => pipe,
        None => look(state, name, chars)?.map(|seen| seen.attributes),
    };
    Ok(match found {
        Ok(attributes) => Answer::new(attributes),
        Err(error) => Answer::fail(error, INVALID_FILE_ATTRIBUTES),
    })
}

/// `GetFileAttributesA`。
///
/// # Errors
/// [`look`] の拒むものとパイプの拒むもの。
pub fn get_file_attributes_a(state: &mut dyn Looking, (name,): (Va,)) -> Result<Answer, Halt> {
    attributes(state, name, Encoding::Ansi)
}

/// `GetFileAttributesW`。
///
/// # Errors
/// [`get_file_attributes_a`] と同じ。
pub fn get_file_attributes_w(state: &mut dyn Looking, (name,): (Va,)) -> Result<Answer, Halt> {
    attributes(state, name, Encoding::Wide)
}
