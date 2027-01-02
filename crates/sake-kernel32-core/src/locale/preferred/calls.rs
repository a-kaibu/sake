//! 表示言語の一覧を聞いて置く関数。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{Flags, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use kome::ThreadId;

use super::{Language, Preferred, add, found, merged, packed};
use crate::codepage::CodePage;
use crate::locale::calls::threads::locale_of;
use crate::locale::numbered;
use crate::region::RegionCase;

/// 表示言語の関数の借りる状態。
pub struct Speaking<'a> {
    /// 実行の設定の ANSI コードページ。
    pub code_page: CodePage,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// スレッドごとに置いた言語。
    pub preferred: &'a mut Preferred,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// MUI_LANGUAGE_ID。
const AS_ID: u32 = 0x4;
/// MUI_LANGUAGE_NAME。
const AS_NAME: u32 = 0x8;
/// MUI_MERGE_SYSTEM_FALLBACK。
const MERGE_SYSTEM: u32 = 0x10;
/// MUI_MERGE_USER_FALLBACK。
const MERGE_USER: u32 = 0x20;
/// MUI_THREAD_LANGUAGES。
const THREAD_ONLY: u32 = 0x40;
/// スレッドに置ける言語の数。
const MOST: usize = 5;
/// 読む引数の一覧の言語の数の上限。
const READ_MOST: usize = 64;
/// 言語の名前か番号の長さの上限 (単位)。
const NAME_MOST: usize = 85;

/// 聞く一覧。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Of {
    /// 利用者か機械の一覧。
    System,
    /// 呼んだスレッドの一覧。
    Thread,
}

/// GetPreferredUILanguages の引数: 旗、言語の数の出力先、入れ物、入れ物の大きさの入出力。
type GetArgs = (Flags, Va, Va, Va);

fn refused(case: RegionCase) -> Halt {
    Halt::Refused(case.into())
}

/// UI の言語。
fn system_language(code_page: CodePage) -> Result<Language, Halt> {
    let id = locale_of(code_page);
    numbered(id).map(|known| Language { name: known.specific_name.to_owned(), id }).ok_or_else(|| refused(RegionCase::LanguageNeutralUnmeasured))
}

fn write_number(state: &mut Speaking<'_>, at: Va, value: usize) -> Result<(), Halt> {
    let value = u32::try_from(value).map_err(|_| refused(RegionCase::LanguageListTooLong))?;
    state.guest.write(at, &value.to_le_bytes())
}

/// 旗の誤り。スレッドの版は、入れ物があれば空の一覧を書く。
fn invalid(state: &mut Speaking<'_>, of: Of, buffer: Va) -> Result<Answer, Halt> {
    if of == Of::Thread && buffer.get() != 0 {
        state.guest.write(buffer, &[0; 4])?;
    }
    Ok(Answer::fail(WinError::INVALID_PARAMETER, 0))
}

/// 一覧を聞く。
fn get(mut state: Speaking<'_>, of: Of, (flags, count, buffer, size): GetArgs) -> Result<Answer, Halt> {
    let flags = flags.0;
    let (format, merge) = (flags & (AS_ID | AS_NAME), flags & (MERGE_SYSTEM | MERGE_USER | THREAD_ONLY));
    if flags & 1 != 0 || format == AS_ID | AS_NAME {
        return invalid(&mut state, of, buffer);
    }
    if flags != format | merge {
        return Err(refused(RegionCase::LanguageFlagsUnmeasured));
    }
    let list = match of {
        Of::System => {
            if merge != 0 {
                return invalid(&mut state, of, buffer);
            }
            vec![system_language(state.code_page)?]
        }
        Of::Thread => {
            let own = state.preferred.0.get(&state.thread).cloned().absent_default(Absent::NotFound);
            if merge == THREAD_ONLY {
                own
            } else if merge & THREAD_ONLY != 0 {
                return Err(refused(RegionCase::LanguageFlagsUnmeasured));
            } else {
                merged(&own, &system_language(state.code_page)?, merge & MERGE_SYSTEM != 0).map_err(refused)?
            }
        }
    };
    let units = packed(&list, format == AS_ID);
    let [room] = state.guest.words(size)?;
    if buffer.get() == 0 && room != 0 {
        return Err(refused(RegionCase::LanguageNullBuffer));
    }
    let short = buffer.get() != 0 && sake_num::host_len(room) < units.len();
    if of == Of::Thread || !short {
        write_number(&mut state, count, list.len())?;
    }
    write_number(&mut state, size, units.len())?;
    if short {
        let cleared = sake_num::host_len(room).min(2).saturating_mul(2);
        state.guest.write(buffer, [0; 4].get(..cleared).absent_default(Absent::PastEnd))?;
        return Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, 0));
    }
    if buffer.get() != 0 {
        let bytes: Vec<u8> = units.iter().flat_map(|unit| unit.to_le_bytes()).collect();
        state.guest.write(buffer, &bytes)?;
    }
    Ok(Answer::new(1))
}

/// `GetUserPreferredUILanguages(旗, 数, 入れ物, 大きさ)` と `GetSystemPreferredUILanguages`。
///
/// # 契約
/// - 拒む: 測っていない旗と、大きさのある NULL の入れ物は扱わない場合。書けなければ access violation
/// - 後: UI の言語一つの一覧 @test(sake::guests region::the_default_host_matches_windows) @test(a_system_list_is_one_language)
///
/// # Errors
/// 上の拒むもの。
pub fn get_system_preferred(state: Speaking<'_>, args: GetArgs) -> Result<Answer, Halt> {
    get(state, Of::System, args)
}

/// `GetThreadPreferredUILanguages(旗, 数, 入れ物, 大きさ)`。
///
/// # 契約
/// - 拒む: 測っていない旗と中立の言語、大きさのある NULL の入れ物は扱わない場合。書けなければ access violation
/// - 後: 呼んだスレッドの一覧 @test(sake::guests region::the_default_host_matches_windows) @test(a_set_list_is_read_back)
///
/// # Errors
/// 上の拒むもの。
pub fn get_thread_preferred(state: Speaking<'_>, args: GetArgs) -> Result<Answer, Halt> {
    get(state, Of::Thread, args)
}

/// 0 で終えた文字列を、空の文字列まで読む。
fn read_list(state: &mut Speaking<'_>, list: Va) -> Result<Vec<Vec<u16>>, Halt> {
    let mut texts = Vec::new();
    let mut at = list.get();
    while at != 0 {
        let text = state.guest.wide_string(Va::new(at), NAME_MOST)?.ok_or_else(|| refused(RegionCase::LanguageListTooLong))?;
        if text.is_empty() {
            break;
        }
        if texts.len() >= READ_MOST {
            return Err(refused(RegionCase::LanguageListTooLong));
        }
        let bytes = text.len().saturating_add(1).saturating_mul(2);
        at = u32::try_from(bytes).ok().map(|bytes| at.wrapping_add(bytes)).ok_or_else(|| refused(RegionCase::LanguageListTooLong))?;
        texts.push(text);
    }
    Ok(texts)
}

/// `SetThreadPreferredUILanguages(旗, 一覧, 数)`: 呼んだスレッドの言語を置き換える。
///
/// # 契約
/// - 拒む: 測っていない旗は扱わない場合。読めなければ・書けなければ access violation
/// - 後: 知っている言語を順に 5 つまで覚え、その数を書く。一つも知らなければ ERROR_GEN_FAILURE で前のまま。空か NULL の一覧は消すだけで数を書かない @test(sake::guests region::the_default_host_matches_windows) @test(a_set_list_is_read_back)
///
/// # Errors
/// 上の拒むもの。
pub fn set_thread_preferred(mut state: Speaking<'_>, (flags, list, count): (Number, Va, Va)) -> Result<Answer, Halt> {
    let ids = match flags.0 {
        0 | AS_NAME => false,
        AS_ID => true,
        12 => return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)),
        _ => return Err(refused(RegionCase::LanguageFlagsUnmeasured)),
    };
    let texts = read_list(&mut state, list)?;
    if texts.is_empty() {
        state.preferred.0.remove(&state.thread);
        return Ok(Answer::new(1));
    }
    let mut own = Vec::new();
    for language in texts.iter().filter_map(|text| found(text, ids)) {
        add(&mut own, language);
    }
    own.truncate(MOST);
    if own.is_empty() {
        return Ok(Answer::fail(WinError::GEN_FAILURE, 0));
    }
    if count.get() != 0 {
        write_number(&mut state, count, own.len())?;
    }
    state.preferred.0.insert(state.thread, own);
    Ok(Answer::new(1))
}

/// `GetThreadUILanguage`。呼んだスレッドに置いた一覧の最初の言語、無ければ UI の言語。
///
/// # 契約
/// - 拒む: 番号の無いコードページの UI の言語は扱わない使い方
/// - 後: 上の通りで、最後のエラーは変えない @test(the_ui_language_follows_the_thread_list) @test(sake::guests procinfo::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn get_thread_ui_language(state: Speaking<'_>, (): ()) -> Result<Answer, Halt> {
    let first = state.preferred.0.get(&state.thread).and_then(|list| list.first()).map(|language| language.id);
    Ok(Answer::new(match first {
        Some(id) => id,
        None => system_language(state.code_page)?.id,
    }))
}
