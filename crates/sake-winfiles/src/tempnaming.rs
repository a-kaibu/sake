//! 一時ファイルの名前 (`GetTempFileNameA`・`GetTempFileNameW`)。
//!
//! 全て Windows 実機 (guest/tmpname.golden、W 版は guest/searchpath.golden の temporary) で測った:
//! - 名前はディレクトリの名前 (区切りで終わらなければ `\` を足す)、接頭辞の先頭の 3 文字、番号の 16 進の大文字 (0 を
//!   詰めない)、`.tmp` を並べる。
//! - 0 でない番号は下位 16 ビットを使い、ファイルを作らずにその番号を返す。最後のエラーは変えない。
//! - 番号 0 は GetTickCount の下位 16 ビットから始め (0 は失敗の答えなので 1 にする)、同じ名前のファイルがあれば一つずつ
//!   増やして、無い名前のファイルを作って閉じ、その番号を返す。最後のエラーは 0。
//! - 無いディレクトリと、ファイルや使えない名前は 0 と ERROR_DIRECTORY で、A 版は名前を書かず、W 版は渡した
//!   ディレクトリの名前を書く。

#[cfg(test)]
mod tests;

use sake_host::{Create, FileToken, HostPath, OpenHow, StorageError};
use sake_kernel32_core::cases::Kernel32Case;
use sake_winapi::encoding::Encoding;
use sake_kernel32_core::files::tempname::{first_number, temp_name, usable_number};
use sake_text::Wide;
use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::opening::Creating;
use crate::path::{BACKSLASH, PathError, encode_units, resolve_wide, terminated};
use crate::stamps::Entry;
use crate::volume::{Kind, read_text};

/// 一時ファイルの名前を作る関数の触る所。
pub trait TempNaming: Creating {
    /// GetTickCount の時刻 (ミリ秒)。
    fn tick_millis(&self) -> u64;

    /// 記憶域で開いたファイルを閉じる。
    fn close_stored(&mut self, file: FileToken);
}

/// GetTempFileName の引数: ディレクトリ・接頭辞・番号・入れ物。
pub type TempArgs = (Va, Va, Number, Va);

fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

fn path_refused(error: PathError) -> Halt {
    match error {
        PathError::Guest(_) => refused(Kernel32Case::UnmeasuredTempDirectoryName),
        PathError::Unsupported(case) => refused(case),
    }
}

/// 名前 `name` の無い最初の番号でファイルを作って閉じ、番号と名前を返す。
fn make_free(state: &mut dyn TempNaming, dir: &[u16], prefix: &[u16]) -> Result<(u16, Vec<u16>), Halt> {
    let mut number = first_number(state.tick_millis());
    for _ in 0..u16::MAX {
        number = usable_number(number);
        let name = temp_name(dir, prefix, number);
        let file = resolve_wide(&Wide::new(name.clone()), state.current_dir()).map_err(path_refused)?;
        match state.open_stored(&file, OpenHow { read: false, write: true, create: Create::New, truncate: false }) {
            Ok(opened) => {
                state.close_stored(opened.file);
                born(state, &file)?;
                return Ok((number, name));
            }
            Err(StorageError::AlreadyExists) => number = number.wrapping_add(1),
            Err(error @ (StorageError::NotFound | StorageError::PathNotFound | StorageError::AccessDenied | StorageError::IsDirectory | StorageError::NotEmpty | StorageError::NotDirectory | StorageError::Failed)) => return Err(Halt::Storage(error)),
        }
    }
    Err(refused(Kernel32Case::EveryTempNameTaken))
}

/// 作ったファイルの時刻を付けて、知らせる。
fn born(state: &mut dyn TempNaming, file: &HostPath) -> Result<(), Halt> {
    let now = state.clock();
    state.table().born(file.folded(), Entry::File, now);
    state.created(&file.folded(), Kind::File)
}

/// GetTempFileNameA・GetTempFileNameW。
fn temp_file_name(state: &mut dyn TempNaming, chars: Encoding, (dir, prefix, unique, buffer): TempArgs) -> Result<Answer, Halt> {
    let dir = read_text(state, dir, chars)?;
    // W 版は接頭辞を読む前に、渡したディレクトリを入れ物へ写す (guest/rawptrk.golden の GetTempFileNameW.prefix)。
    if chars == Encoding::Wide {
        state.guest().write(buffer, &terminated(&dir))?;
    }
    let prefix = read_text(state, prefix, chars)?;
    if chars == Encoding::Ansi && prefix.iter().any(|unit| *unit >= 0x80) {
        return Err(refused(Kernel32Case::NonAsciiTempPrefix));
    }
    let empty = dir.is_empty();
    let place: &[u16] = if empty { &[BACKSLASH] } else { &dir };
    let not_directory = Ok(Answer::fail(WinError::DIRECTORY, 0));
    let path = match resolve_wide(&Wide::new(place.to_vec()), state.current_dir()) {
        Ok(path) => path,
        Err(PathError::Guest(_)) => return not_directory,
        Err(PathError::Unsupported(case)) => return Err(refused(case)),
    };
    match state.stored_length(&path) {
        Err(StorageError::IsDirectory) => {}
        Ok(_) | Err(StorageError::NotFound | StorageError::PathNotFound) => return not_directory,
        Err(error @ (StorageError::AccessDenied | StorageError::AlreadyExists | StorageError::NotEmpty | StorageError::NotDirectory | StorageError::Failed)) => return Err(Halt::Storage(error)),
    }
    let [low, high, ..] = unique.0.to_le_bytes();
    let given = u16::from_le_bytes([low, high]);
    let (number, name) = if given == 0 { make_free(state, &dir, &prefix)? } else { (given, temp_name(&dir, &prefix, given)) };
    let bytes = match chars {
        Encoding::Wide => terminated(&name),
        Encoding::Ansi => {
            let mut bytes = encode_units(&name, state.code_page()).map_err(|error| match error {
                PathError::Guest(_) => refused(Kernel32Case::InvalidName),
                PathError::Unsupported(case) => refused(case),
            })?;
            bytes.push(0);
            bytes
        }
    };
    state.guest().write(buffer, &bytes)?;
    let error = if given == 0 {
        Some(WinError::SUCCESS)
    } else if empty {
        Some(WinError::PATH_NOT_FOUND)
    } else {
        None
    };
    Ok(Answer { error, ..Answer::new(u32::from(number)) })
}

/// `GetTempFileNameA(ディレクトリ, 接頭辞, 番号, 入れ物)`。
///
/// # Errors
/// NULL・長すぎる引数、A 版の ASCII でない接頭辞、扱わない道筋、全ての番号の名前があること、無い・ある以外の記憶域の
/// 失敗。読めないか書けなければ [`Halt::Fault`]。
pub fn get_temp_file_name_a(state: &mut dyn TempNaming, args: TempArgs) -> Result<Answer, Halt> {
    temp_file_name(state, Encoding::Ansi, args)
}

/// `GetTempFileNameW`。
///
/// # Errors
/// [`get_temp_file_name_a`] と同じ。
pub fn get_temp_file_name_w(state: &mut dyn TempNaming, args: TempArgs) -> Result<Answer, Halt> {
    temp_file_name(state, Encoding::Wide, args)
}
