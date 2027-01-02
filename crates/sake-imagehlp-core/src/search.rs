//! シンボルの処理の始め、終わりと、シンボルを探す道。動きは guest/dbgsym.golden と guest/dbgpath.golden。

#[cfg(test)]
mod tests;

use sake_winapi::args::{Flags, Handle};
use sake_winapi::encoding::Encoding;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};
use sake_winfiles::path::decode;
use sake_winfiles::path::encode_units;

use crate::cases::ImagehlpCase;
use sake_ordered::BTreeMap;
use crate::symbols::{Debugging, Invaded, Session, guest, own};

/// 探す道の長さの上限 (単位)。
const PATH_LIMIT: usize = 4096;
/// 探す道を渡さないと、この変数の道を足す。
const VARIABLE: &[u8] = b"_NT_SYMBOL_PATH";

/// ゲストの `at` の、`chars` の文字列の単位。
fn units<D: Debugging>(state: &mut D, at: Va, chars: Encoding) -> Result<Vec<u16>, Halt> {
    let long = || Halt::Refused(ImagehlpCase::LongSearchPath.into());
    match chars {
        Encoding::Wide => guest(state).wide_string(at, PATH_LIMIT)?.ok_or_else(long),
        Encoding::Ansi => {
            let text = guest(state).c_string(at, PATH_LIMIT)?.ok_or_else(long)?;
            decode(&text, state.names()).map_err(|_| Halt::Refused(ImagehlpCase::SearchPathCharacters.into()))
        }
    }
}

/// 道を渡さないときの道: 現在のディレクトリ `.` と、`_NT_SYMBOL_PATH` があればその道。
fn default_search<D: Debugging>(state: &mut D) -> Result<Vec<u16>, Halt> {
    let mut search = vec![u16::from(b'.')];
    if let Some(value) = state.environment(VARIABLE)? {
        let value = decode(&value, state.names()).map_err(|_| Halt::Refused(ImagehlpCase::SearchPathCharacters.into()))?;
        search.push(u16::from(b';'));
        search.extend(value);
    }
    Ok(search)
}

/// 道を渡さない (NULL) なら [`default_search`] で ERROR_ENVVAR_NOT_FOUND、渡せばその道でエラー 0。
fn chosen<D: Debugging>(state: &mut D, path: Va, chars: Encoding) -> Result<(Vec<u16>, WinError), Halt> {
    if path.get() == 0 {
        return Ok((default_search(state)?, WinError::ENVVAR_NOT_FOUND));
    }
    Ok((units(state, path, chars)?, WinError::SUCCESS))
}

/// SymInitialize の本体。始めた所があれば数を足す (A 版だけで始めた所の A 版は断る)。
fn initialize<D: Debugging>(mut state: D, (process, path, invade): (Handle, Va, Flags), chars: Encoding) -> Result<Answer, Halt> {
    let process = own(process)?;
    let invaded = if invade.0 == 0 { Invaded::Nothing } else { Invaded::Loaded };
    if let Some(session) = state.sessions().opened.get_mut(&process) {
        if chars == Encoding::Ansi && session.chars == Encoding::Ansi {
            return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
        }
        if session.invaded != invaded {
            return Err(Halt::Refused(ImagehlpCase::ReinvadingSession.into()));
        }
        session.references = session.references.checked_add(1).ok_or(Halt::Refused(ImagehlpCase::ReinvadingSession.into()))?;
        if chars == Encoding::Wide {
            session.chars = Encoding::Wide;
        }
        return Ok(Answer::fail(WinError::INVALID_HANDLE, 1));
    }
    let (search, error) = chosen(&mut state, path, chars)?;
    // 取り込むと、モジュールを読んだ後の最後のエラーは 0。
    let error = if invaded == Invaded::Loaded { WinError::SUCCESS } else { error };
    state.sessions().opened.insert(process, Session { invaded, chars, references: 1, search, added: BTreeMap::new() });
    Ok(Answer::fail(error, 1))
}

/// `SymInitialize(プロセス, 探す道, 取り込むか)`。
///
/// # 契約
/// - 拒む: 現在のプロセスの他のハンドル、4096 単位以上の道、二度目で取り込むかが違うもの
/// - 後: 初めてなら TRUE。A 版だけで始めた所の二度目は FALSE で ERROR_INVALID_PARAMETER、他の二度目は数を足して TRUE で ERROR_INVALID_HANDLE
///   @test(the_references_follow_a_model) @test(sake::guests dbgpath::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、読めない道。
pub fn sym_initialize<D: Debugging>(state: D, args: (Handle, Va, Flags)) -> Result<Answer, Halt> {
    initialize(state, args, Encoding::Ansi)
}

/// `SymInitializeW`。
///
/// # 契約
/// - 拒む: [`sym_initialize`] と同じ
/// - 後: 道を UTF-16 で読む他は [`sym_initialize`] と同じで、二度目は必ず数を足す @test(the_references_follow_a_model)
///
/// # Errors
///
/// 上の拒むものと、読めない道。
pub fn sym_initialize_w<D: Debugging>(state: D, args: (Handle, Va, Flags)) -> Result<Answer, Halt> {
    initialize(state, args, Encoding::Wide)
}

/// `SymCleanup(プロセス)`。
///
/// # 契約
/// - 拒む: 現在のプロセスの他のハンドル
/// - 後: 始めていれば数を一つ減らし (0 になれば終える) TRUE、いなければ FALSE で ERROR_INVALID_HANDLE @test(the_references_follow_a_model)
///
/// # Errors
///
/// 上の拒むもの。
pub fn sym_cleanup<D: Debugging>(mut state: D, (process,): (Handle,)) -> Result<Answer, Halt> {
    let process = own(process)?;
    let Some(session) = state.sessions().opened.get_mut(&process) else { return Ok(Answer::fail(WinError::INVALID_HANDLE, 0)) };
    session.references = session.references.saturating_sub(1);
    if session.references == 0 {
        state.sessions().opened.remove(&process);
    }
    Ok(Answer::fail(WinError::SUCCESS, 1))
}

/// `out` へ `length` 単位のバッファの内の文字列を書く。道が入らなければ、終わりの 0 だけを書く。
fn get<D: Debugging>(mut state: D, (process, out, length): (Handle, Va, Flags), chars: Encoding) -> Result<Answer, Halt> {
    let process = own(process)?;
    let Some(search) = state.sessions().opened.get(&process).map(|session| session.search.clone()) else {
        // 始めていないときは、A 版だけが空の文字列を書く。
        if chars == Encoding::Ansi && length.0 > 0 {
            guest(&mut state).write(out, &[0])?;
        }
        return Ok(Answer::fail(WinError::INVALID_HANDLE, 0));
    };
    // 長さ 0 のバッファは、A 版は失敗し、W 版は終わりの 0 を書く。
    if length.0 == 0 && chars == Encoding::Ansi {
        return Ok(Answer::fail(WinError::NOT_ENOUGH_MEMORY, 0));
    }
    let text = match chars {
        Encoding::Wide => search.iter().flat_map(|unit| unit.to_le_bytes()).collect(),
        Encoding::Ansi => {
            let page = state.names().region;
            encode_units(&search, page).map_err(|_| Halt::Refused(ImagehlpCase::SearchPathCharacters.into()))?
        }
    };
    let width = chars.terminator().len();
    let fits = text.len().checked_div(width).is_some_and(|units| units < sake_num::host_len(length.0));
    let mut written = if fits { text } else { Vec::new() };
    written.extend(chars.terminator());
    guest(&mut state).write(out, &written)?;
    Ok(Answer::fail(WinError::SUCCESS, 1))
}

/// `SymGetSearchPath(プロセス, バッファ, 文字数)`。
///
/// # 契約
/// - 拒む: 現在のプロセスの他のハンドル、そのコードページに無い文字
/// - 後: 道が長さより短ければ道と終わりの 0、そうでなければ終わりの 0 だけを書いて TRUE。長さ 0 は FALSE、始めていなければ FALSE で ERROR_INVALID_HANDLE
///   @test(the_path_fits_or_is_emptied) @test(sake::guests dbgpath::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、書けないバッファ。
pub fn sym_get_search_path<D: Debugging>(state: D, args: (Handle, Va, Flags)) -> Result<Answer, Halt> {
    get(state, args, Encoding::Ansi)
}

/// `SymGetSearchPathW`。
///
/// # 契約
/// - 拒む: [`sym_get_search_path`] と同じ
/// - 後: 単位で数える他は [`sym_get_search_path`] と同じで、長さ 0 でも終わりの 0 を書いて TRUE @test(the_path_fits_or_is_emptied)
///
/// # Errors
///
/// 上の拒むものと、書けないバッファ。
pub fn sym_get_search_path_w<D: Debugging>(state: D, args: (Handle, Va, Flags)) -> Result<Answer, Halt> {
    get(state, args, Encoding::Wide)
}

/// SymSetSearchPath の本体。
fn set<D: Debugging>(mut state: D, (process, path): (Handle, Va), chars: Encoding) -> Result<Answer, Halt> {
    let process = own(process)?;
    if !state.sessions().opened.contains_key(&process) {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, 0));
    }
    let (search, error) = chosen(&mut state, path, chars)?;
    if let Some(session) = state.sessions().opened.get_mut(&process) {
        session.search = search;
    }
    Ok(Answer::fail(error, 1))
}

/// `SymSetSearchPath(プロセス, 道)`。
///
/// # 契約
/// - 拒む: 現在のプロセスの他のハンドル、4096 単位以上の道
/// - 後: 道を替えて TRUE。NULL は始めの道に戻して ERROR_ENVVAR_NOT_FOUND。始めていなければ FALSE で ERROR_INVALID_HANDLE
///   @test(the_path_fits_or_is_emptied) @test(sake::guests dbgpath::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、読めない道。
pub fn sym_set_search_path<D: Debugging>(state: D, args: (Handle, Va)) -> Result<Answer, Halt> {
    set(state, args, Encoding::Ansi)
}

/// `SymSetSearchPathW`。
///
/// # 契約
/// - 拒む: [`sym_set_search_path`] と同じ
/// - 後: 道を UTF-16 で読む他は [`sym_set_search_path`] と同じ @test(the_path_fits_or_is_emptied)
///
/// # Errors
///
/// 上の拒むものと、読めない道。
pub fn sym_set_search_path_w<D: Debugging>(state: D, args: (Handle, Va)) -> Result<Answer, Halt> {
    set(state, args, Encoding::Wide)
}
