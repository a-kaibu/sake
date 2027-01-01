//! 名前を所の並びから探す関数 (kernel32 の `SearchPathA`・`SearchPathW`・`NeedCurrentDirectoryForExePathA`・`W`)。
//!
//! Windows 実機との照合は guest/searchpath.golden。

mod dirs;
mod names;
#[cfg(test)]
mod tests;

pub use dirs::{standard_dirs, system_dirs};

use sake_core::end::Broken;
use sake_host::HostPath;
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::counts::Cells;
use sake_winapi::encoding::Encoding;
use sake_num::{Absent, OrAbsent as _};
use sake_text::Wide;
use sake_winapi::args::DataLength;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt};

use crate::directories::Directories;
use crate::path::{BACKSLASH, COLON, DOT, Ending, PathError, current_units, decode, encode_units, ending_of, resolve_wide, separator, terminated};
use names::{blank, place_dir, placed, trimmed, undotted};

/// 探す処理の触る所。
pub trait SearchPaths: Directories {
    /// 親の実行ファイルの名前 (既定の ANSI のバイト)。
    fn exe_path(&self) -> &[u8];

    /// 道筋 `path` のファイルかディレクトリが、終わり方 `ending` の名前で在るか。
    ///
    /// # Errors
    /// 記憶域の失敗。
    fn present(&mut self, path: &HostPath, ending: Ending) -> Result<bool, Halt>;

    /// 道筋 `path` が、Windows 実機のシステムのディレクトリに在ると測った DLL か。
    fn system_dll(&self, path: &HostPath) -> bool;
}

/// `SearchPath` の引数: 所の並び、名前、拡張子、入れ物の大きさ、入れ物、最後の部分の番地の書き先。
pub type Args = (Va, Va, Va, DataLength, Va, WordOut);

/// 読む文字列の長さの上限 (Windows の UNICODE_STRING に収まる単位の数)。
const MAX_TEXT: usize = 0x7FFF;
/// 所の並びの区切り。
const SEMICOLON: u16 = 0x3B;

/// 起こらないはずの状態。
const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// 扱わない使い方。
fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 扱わない道筋の止め方。
fn refused_path(error: PathError) -> Halt {
    match error {
        PathError::Guest(_) => refused(Kernel32Case::InvalidName),
        PathError::Unsupported(case) => refused(case),
    }
}

/// 所の並び `places` を探すディレクトリにする。
///
/// # 契約
/// - 拒む: [`resolve_wide`] の扱わない所
/// - 後: 並びが空なら空。他は `;` で分けた各々の所 (空の所は現在のディレクトリ、使えない名前と [`place_dir`] の断るものは飛ばす) @test(listed_places_are_searched_in_order) @test(sake::guests searchpath::the_default_host_matches_windows)
fn listed_dirs(state: &dyn SearchPaths, places: &[u16]) -> Result<Vec<HostPath>, Halt> {
    let mut dirs = Vec::new();
    if places.is_empty() {
        return Ok(dirs);
    }
    let current = state.current_dir();
    for place in places.split(|unit| *unit == SEMICOLON) {
        if place.is_empty() {
            dirs.push(current.clone());
            continue;
        }
        let Some(place) = place_dir(place) else {
            continue;
        };
        match resolve_wide(&Wide::new(place.to_vec()), current) {
            Ok(dir) => dirs.push(dir),
            Err(PathError::Guest(_) | PathError::Unsupported(Kernel32Case::DriveOtherThanC | Kernel32Case::DosDeviceName)) => {}
            Err(PathError::Unsupported(case)) => return Err(refused(case)),
        }
    }
    Ok(dirs)
}

/// 見つけた完全な名前。
struct Located {
    /// `C:\` からの名前の単位。
    text: Vec<u16>,
    /// 最後の部分の始まり。名前が区切りで終われば名前の先頭。
    part: usize,
}

/// 空でない名前 `name` に拡張子 `extension` を足すか決めて、所 `places` (無ければ既定の並び) から探す。
///
/// # 契約
/// - 拒む: 扱わない名前か、記憶域の失敗
/// - 後: 初めに在ったファイルかディレクトリの完全な名前。使えない名前と、どこにも無い名前は `None` @test(listed_places_are_searched_in_order) @test(sake::guests mmioname::the_default_host_matches_windows)
fn locate(state: &mut dyn SearchPaths, places: Option<&[u16]>, name: &[u16], extension: &[u16]) -> Result<Option<Located>, Halt> {
    let mut wanted = name.to_vec();
    if undotted(name) {
        wanted.extend_from_slice(extension);
    }
    wanted.truncate(trimmed(&wanted).len());
    let dirs = if wanted.get(1) == Some(&COLON) && !wanted.get(2).is_some_and(|unit| separator(*unit)) {
        Vec::new()
    } else if placed(&wanted) {
        vec![state.current_dir().clone()]
    } else {
        match places {
            Some(places) => listed_dirs(state, places)?,
            None => standard_dirs(state)?,
        }
    };
    // 点だけの部分 (`...`) は消えて、所そのものを区切りで終わる名前で探すことになる。
    let ending = if wanted.is_empty() {
        wanted.push(DOT);
        Ending::Separator
    } else {
        ending_of(&wanted)
    };
    let wanted = Wide::new(wanted);
    for dir in dirs {
        let path = match resolve_wide(&wanted, &dir) {
            Ok(path) => path,
            Err(PathError::Guest(_) | PathError::Unsupported(Kernel32Case::DriveOtherThanC | Kernel32Case::DosDeviceName)) => return Ok(None),
            Err(PathError::Unsupported(case)) => return Err(refused(case)),
        };
        if !(state.present(&path, ending)? || ending == Ending::Name && state.system_dll(&path)) {
            continue;
        }
        let mut text = current_units(&path);
        if ending == Ending::Separator && !path.parts().is_empty() {
            text.push(BACKSLASH);
        }
        let start = text.iter().rposition(|unit| *unit == BACKSLASH).map(|at| at.saturating_add(1)).absent(Absent::NotFound, 0);
        let part = if start < text.len() { start } else { 0 };
        return Ok(Some(Located { text, part }));
    }
    Ok(None)
}

/// 名前 `name` (既定の ANSI のバイト) のファイルかディレクトリを、既定の並びから探す。
///
/// # 契約
/// - 拒む: 扱わない名前か、記憶域の失敗
/// - 後: 初めに在ったものの、ドライブからの完全な名前 (ANSI のバイト)。空の名前は ERROR_INVALID_PARAMETER、どこにも無ければ ERROR_FILE_NOT_FOUND @test(names_are_found_in_the_standard_places) @test(sake::guests mmioname::the_default_host_matches_windows)
///
/// # Errors
/// 扱わない名前と、記憶域の失敗。
pub fn find(state: &mut dyn SearchPaths, name: &[u8]) -> Result<Result<Vec<u8>, WinError>, Halt> {
    if name.is_empty() {
        return Ok(Err(WinError::INVALID_PARAMETER));
    }
    let code_page = state.code_page();
    let units = decode(name, sake_kernel32_core::files::names::NamePage::ansi(code_page)).map_err(refused_path)?;
    match locate(state, None, &units, &[])? {
        Some(found) => Ok(Ok(encode_units(&found.text, code_page).map_err(refused_path)?)),
        None => Ok(Err(WinError::FILE_NOT_FOUND)),
    }
}

/// 文字列の引数 `at` を UTF-16 の単位にして読む (NULL は `None`。A 版は受け取る名前のコードページで読む)。
fn optional(state: &mut dyn SearchPaths, chars: Encoding, at: Va) -> Result<Option<Vec<u16>>, Halt> {
    if at.get() == 0 {
        return Ok(None);
    }
    let too_long = || refused(Kernel32Case::TextTooLong);
    let limit = MAX_TEXT.saturating_add(1);
    match chars {
        Encoding::Wide => Ok(Some(state.guest().wide_string(at, limit)?.ok_or_else(too_long)?)),
        Encoding::Ansi => {
            let bytes = state.guest().c_string(at, limit)?.ok_or_else(too_long)?;
            Ok(Some(decode(&bytes, state.name_page()).map_err(refused_path)?))
        }
    }
}

/// 書き戻す名前: 入れ物へのバイト、終わりの 0 を含む単位の数、最後の部分の入れ物の中の位置 (バイト)。
struct Written {
    bytes: Vec<u8>,
    units: u32,
    part: u32,
}

fn written(state: &dyn SearchPaths, chars: Encoding, found: &Located) -> Result<Written, Halt> {
    let counted = |count: usize| u32::try_from(count).map_err(|_| refused(Kernel32Case::TextTooLong));
    let head = found.text.get(..found.part).absent_default(Absent::PastEnd);
    match chars {
        Encoding::Wide => Ok(Written {
            bytes: terminated(&found.text),
            units: counted(found.text.len().saturating_add(1))?,
            part: counted(Cells { count: head.len(), width: 2 }.bytes())?,
        }),
        Encoding::Ansi => {
            let mut bytes = encode_units(&found.text, state.code_page()).map_err(refused_path)?;
            bytes.push(0);
            Ok(Written { units: counted(bytes.len())?, bytes, part: counted(encode_units(head, state.code_page()).map_err(refused_path)?.len())? })
        }
    }
}

/// `SearchPath` の共通の手順。
fn search_path(state: &mut dyn SearchPaths, chars: Encoding, (places, name, extension, size, buffer, part): Args) -> Result<Answer, Halt> {
    let wide = chars == Encoding::Wide;
    if wide && part.at().get() != 0 {
        state.guest().write(part.at(), &part.encoded(0))?;
    }
    let name = match optional(state, chars, name)? {
        Some(name) if !blank(&name) => name,
        Some(_) | None => return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)),
    };
    let places = optional(state, chars, places)?;
    let extension = optional(state, chars, extension)?.absent_default(Absent::Omitted);
    let Some(found) = locate(state, places.as_deref(), &name, &extension)? else {
        if wide && places.is_none() && name.get(1) != Some(&COLON) && !placed(&name) && size.0 != 0 {
            state.guest().write(buffer, &[0; 2])?;
        }
        return Ok(Answer::fail(WinError::FILE_NOT_FOUND, 0));
    };
    let Written { bytes, units: needed, part: offset } = written(state, chars, &found)?;
    if needed > size.0 {
        if wide && size.0 != 0 {
            state.guest().write(buffer, &[0; 2])?;
        }
        return Ok(Answer::new(needed));
    }
    state.guest().write(buffer, &bytes)?;
    if part.at().get() != 0 {
        let at = buffer.get().checked_add(offset).ok_or_else(|| broken("名前の部分の番地"))?;
        state.guest().write(part.at(), &part.encoded(at))?;
    }
    Ok(Answer::new(needed.saturating_sub(1)))
}

/// `SearchPathA(所の並び, 名前, 拡張子, 大きさ, 入れ物, 最後の部分)`。
///
/// # Errors
/// 扱わない名前、長すぎる文字列、記憶域の失敗、読み書きできない番地。
pub fn search_path_a(state: &mut dyn SearchPaths, args: Args) -> Result<Answer, Halt> {
    search_path(state, Encoding::Ansi, args)
}

/// `SearchPathW(所の並び, 名前, 拡張子, 大きさ, 入れ物, 最後の部分)`。
///
/// # Errors
/// [`search_path_a`] と同じ。
pub fn search_path_w(state: &mut dyn SearchPaths, args: Args) -> Result<Answer, Halt> {
    search_path(state, Encoding::Wide, args)
}

/// `NeedCurrentDirectoryForExePath` の共通の手順。
fn need_current_directory(state: &mut dyn SearchPaths, chars: Encoding, name: Va) -> Result<Answer, Halt> {
    if name.get() == 0 {
        return Err(refused(Kernel32Case::NullName));
    }
    let limit = crate::path::MAX_PATH_CHARS.saturating_add(1);
    let over = || refused(Kernel32Case::NameOverMaxPath);
    let units = match chars {
        Encoding::Wide => state.guest().wide_string(name, limit)?.ok_or_else(over)?,
        Encoding::Ansi => {
            let bytes = state.guest().c_string(name, limit)?.ok_or_else(over)?;
            decode(&bytes, state.name_page()).map_err(refused_path)?
        }
    };
    let code_page = state.code_page();
    let always = state.environment().value(b"NoDefaultCurrentDirectoryInExePath", code_page).map_err(broken)?.is_none();
    Ok(Answer::new(u32::from(always || units.contains(&BACKSLASH))))
}

/// `NeedCurrentDirectoryForExePathA(名前)`。
///
/// # Errors
/// NULL の名前、MAX_PATH を超える名前、読めない名前。
pub fn need_current_directory_for_exe_path_a(state: &mut dyn SearchPaths, (name,): (Va,)) -> Result<Answer, Halt> {
    need_current_directory(state, Encoding::Ansi, name)
}

/// `NeedCurrentDirectoryForExePathW(名前)`。
///
/// # Errors
/// [`need_current_directory_for_exe_path_a`] と同じ。
pub fn need_current_directory_for_exe_path_w(state: &mut dyn SearchPaths, (name,): (Va,)) -> Result<Answer, Halt> {
    need_current_directory(state, Encoding::Wide, name)
}
