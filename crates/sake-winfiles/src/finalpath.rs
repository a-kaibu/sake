//! 開いたファイルとディレクトリの、ディスクの上の名前 (kernel32 の `GetFinalPathNameByHandleA`・`GetFinalPathNameByHandleW`)。
//!
//! Windows 実機との照合は guest/finalpath.golden。名前は `\\?\C:\` の形で、各々の部分は開いたときに書いた綴りでなく、
//! 置かれた綴り。
//! - 収まれば名前を書いて長さを返す。収まらなければ何も書かず、W は終わりの 0 を含めた長さと ERROR_NOT_ENOUGH_MEMORY、
//!   A は名前の長さ (終わりの 0 を含まない)。
//! - ハンドルと旗の誤りはそのエラーで 0。

#[cfg(test)]
mod tests;

use sake_core::end::Broken;
use sake_host::HostPath;
use sake_kernel32_core::cases::Kernel32Case;
use sake_winapi::encoding::Encoding;
use sake_kernel32_core::files::finalpath::{ManyForms, Volume, volume_of};
use sake_kernel32_core::handles::Object;
use sake_text::Wtf8;
use sake_winapi::args::{DataLength, Flags, Handle};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::directories::{Out, write_name};
use crate::files::Files;
use crate::longname::{LongNames, stored_name};
use crate::path::{PathError, current_units, encode_units};

/// ディスクの上の名前の関数の触る所。
pub trait FinalPaths: LongNames {
    /// ハンドルの指すもの。
    fn opened(&self, handle: Handle) -> Option<Object>;

    /// 開いているファイルとディレクトリ。
    fn open_files(&self) -> &Files;
}

/// 関数の引数。
pub type Args = (Handle, Va, DataLength, Flags);

/// 起こらないはずの状態。
const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// 扱わない使い方。
fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// ハンドル `handle` の指すファイルかディレクトリの道筋の、置かれた綴り。
///
/// パイプと標準の出力は ERROR_BAD_PATHNAME (標準の出力は受け取る側のあるパイプ、GetFileType と同じ)、他と無効な
/// ハンドルは ERROR_INVALID_HANDLE。
fn stored_path(state: &mut dyn FinalPaths, handle: Handle) -> Result<Result<HostPath, WinError>, Halt> {
    let folded = match state.opened(handle) {
        Some(Object::File(key)) => state.open_files().path(key).ok_or(broken("ハンドルの指すファイルが無い"))?.clone(),
        Some(Object::Directory(key)) => state.open_files().directory(key).ok_or(broken("ハンドルの指すディレクトリが無い"))?.path().clone(),
        Some(Object::Pipe(_) | Object::ConsoleOutput(_)) => return Ok(Err(WinError::BAD_PATHNAME)),
        Some(Object::Null) => return Err(refused(Kernel32Case::FinalPathNullDevice)),
        Some(
            Object::Event(_) | Object::Thread(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Key(..) | Object::Process(_) | Object::Timer(_) | Object::Change(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(..) | Object::Section(..) | Object::Port(_) | Object::Desktop | Object::Station | Object::Socket(_) | Object::Snapshot(_) | Object::Shared(_),
        )
        | None => return Ok(Err(WinError::INVALID_HANDLE)),
    };
    let mut stored: Vec<Wtf8> = Vec::new();
    for part in folded.parts() {
        let name = stored_name(state, &HostPath::new(stored.clone()), part)?;
        stored.push(name);
    }
    Ok(Ok(HostPath::new(stored)))
}

/// 名前の長さ `length` の、入れ物の大きさと比べる形。
fn length_of(length: usize) -> Result<u32, Halt> {
    u32::try_from(length).map_err(|_| broken("道筋の名前の長さ"))
}

/// `GetFinalPathNameByHandle(ファイル, 入れ物, 大きさ, 旗)` の共通の手順。
fn answer(state: &mut dyn FinalPaths, chars: Encoding, (handle, buffer, size, flags): Args) -> Result<Answer, Halt> {
    let volume = match volume_of(flags.0) {
        Ok(Some(volume)) => volume,
        Ok(None) => return Err(refused(Kernel32Case::FinalPathVolumeName)),
        Err(ManyForms) => return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)),
    };
    let path = match stored_path(state, handle)? {
        Ok(path) => path,
        Err(error) => return Ok(Answer::fail(error, 0)),
    };
    let text = current_units(&path);
    let units: Vec<u16> = match volume {
        Volume::Dos => r"\\?\".encode_utf16().chain(text).collect(),
        Volume::None => text.into_iter().skip(2).collect(),
    };
    let out = Out { buffer, size: size.0 };
    let dos = (volume == Volume::Dos).then_some(WinError::SUCCESS);
    match chars {
        Encoding::Wide => {
            // 収まらなければ ERROR_NOT_ENOUGH_MEMORY。収まれば VOLUME_NAME_DOS は 0 にし、VOLUME_NAME_NONE は変えない
            // (guest/finalpath.golden の sizes・flags)。
            let error = if out.size <= length_of(units.len())? { Some(WinError::NOT_ENOUGH_MEMORY) } else { dos };
            let bytes: Vec<u8> = units.iter().copied().chain([0]).flat_map(u16::to_le_bytes).collect();
            let written = write_name(state.guest(), out, units.len(), &bytes)?;
            Ok(Answer { error, ..written })
        }
        Encoding::Ansi => {
            let mut bytes = encode_units(&units, state.code_page()).map_err(|error| match error {
                PathError::Unsupported(case) => Halt::Refused(case.into()),
                PathError::Guest(_) => refused(Kernel32Case::InvalidName),
            })?;
            // A 版は収まらなくても名前の長さを返し、何も書かない (guest/finalpath.golden の ansi)。
            let length = bytes.len();
            let returned = length_of(length)?;
            let value = if out.size > returned {
                bytes.push(0);
                write_name(state.guest(), out, length, &bytes)?.value
            } else {
                returned
            };
            Ok(Answer { error: dos, ..Answer::new(value) })
        }
    }
}

/// `GetFinalPathNameByHandleA(ファイル, 入れ物, 大きさ, 旗)`。
///
/// # Errors
/// GUID と NT の形の名前、NULL の入れ物と 0 でない大きさ、NUL は扱わない使い方。記憶域の失敗と書けない入れ物。
pub fn get_final_path_name_by_handle_a(state: &mut dyn FinalPaths, args: Args) -> Result<Answer, Halt> {
    answer(state, Encoding::Ansi, args)
}

/// `GetFinalPathNameByHandleW(ファイル, 入れ物, 大きさ, 旗)`。
///
/// # Errors
/// [`get_final_path_name_by_handle_a`] と同じ。
pub fn get_final_path_name_by_handle_w(state: &mut dyn FinalPaths, args: Args) -> Result<Answer, Halt> {
    answer(state, Encoding::Wide, args)
}
