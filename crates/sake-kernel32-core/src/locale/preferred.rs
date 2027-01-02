//! 表示言語の一覧 (GetUserPreferredUILanguages・GetSystemPreferredUILanguages・GetThreadPreferredUILanguages・
//! SetThreadPreferredUILanguages)。
//!
//! Windows 実機 (guest/region.golden) で測った規則:
//! - 利用者と機械の一覧は UI の言語一つ。旗は MUI_LANGUAGE_NAME (8、0 と同じ) か MUI_LANGUAGE_ID (4) で、他は
//!   ERROR_INVALID_PARAMETER。
//! - スレッドの一覧は、SetThreadPreferredUILanguages で置いた言語 (最大 5 つ、重なりと知らない名前は除く) の後に UI の
//!   言語と、その中立の言語。置いた言語に UI の言語があれば、中立の言語はその直後。MUI_MERGE_SYSTEM_FALLBACK (0x10) は
//!   置いた言語のそれぞれの直後にも中立の言語を置き、MUI_THREAD_LANGUAGES (0x40) は置いた言語だけを返す。
//! - 一覧は 0 で終えた文字列を並べて、もう一つ 0 を置く。空の一覧は 0 を二つ。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::{Flags, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use kome::ThreadId;

use super::calls::threads::locale_of;
use super::{NUMBERED, Numbered, numbered};
use crate::cases::Kernel32Case;
use crate::codepage::CodePage;

#[cfg(test)]
mod tests;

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

/// 一つの言語。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Language {
    /// 名前 (表の書き方)。
    pub name: String,
    /// 番号 (LCID)。
    pub id: u32,
}

impl Language {
    fn of(known: &Numbered) -> Self {
        Self { name: known.name.to_owned(), id: known.id }
    }

    /// 国や文字の種類の無い言語。
    ///
    /// # 契約
    /// - 拒む: `zh` の国のある言語と、区切りが二つ以上の名前は測っていないので `LanguageNeutralUnmeasured`
    /// - 後: 区切りの無い名前は `None`、`言語-国` と `zh-Hans` は言語の中立の言語 @test(a_neutral_language_follows_the_name)
    ///
    /// # Errors
    /// 上の拒むもの。
    pub fn neutral(&self) -> Result<Option<Self>, Kernel32Case> {
        let Some((language, rest)) = self.name.split_once('-') else { return Ok(None) };
        let plain = rest.len() == 2 && language != "zh";
        if !plain && self.name != "zh-Hans" {
            return Err(Kernel32Case::LanguageNeutralUnmeasured);
        }
        match NUMBERED.iter().find(|known| known.name == language) {
            Some(known) => Ok(Some(Self::of(known))),
            None => Err(Kernel32Case::LanguageNeutralUnmeasured),
        }
    }
}

/// 名前 (`ids` なら 16 進の番号) の言語。知らなければ `None`。
fn found(text: &[u16], ids: bool) -> Option<Language> {
    // 言語の名前と番号は ASCII だけ。
    let text: String = text.iter().map(|unit| u8::try_from(*unit).ok().filter(u8::is_ascii).map(char::from)).collect::<Option<_>>()?;
    if ids {
        let id = u32::from_str_radix(&text, 16).ok()?;
        let known = numbered(id)?;
        return Some(Language { name: known.specific_name.to_owned(), id });
    }
    NUMBERED.iter().find(|known| known.name.eq_ignore_ascii_case(&text)).map(Language::of)
}

/// 無ければ足す。
fn add(list: &mut Vec<Language>, language: Language) {
    if !list.iter().any(|have| have.name == language.name) {
        list.push(language);
    }
}

/// 置いた言語 `own` と UI の言語 `system` から、返す一覧を作る。`neutrals` は置いた言語にも中立の言語を続けるか。
///
/// # 契約
/// - 拒む: 中立の言語の分からない言語は `LanguageNeutralUnmeasured`
/// - 後: `own` の順の後に `system` とその中立の言語。重なりは最初の一つ @test(a_list_merges_the_system_language)
///
/// # Errors
/// 上の拒むもの。
pub fn merged(own: &[Language], system: &Language, neutrals: bool) -> Result<Vec<Language>, Kernel32Case> {
    let fallback = system.neutral()?;
    let mut list = Vec::new();
    for language in own {
        add(&mut list, language.clone());
        if neutrals {
            if let Some(neutral) = language.neutral()? {
                add(&mut list, neutral);
            }
        } else if language.name == system.name
            && let Some(neutral) = fallback.clone()
        {
            add(&mut list, neutral);
        }
    }
    add(&mut list, system.clone());
    if let Some(neutral) = fallback {
        add(&mut list, neutral);
    }
    Ok(list)
}

/// 一覧を、名前か 4 桁の番号の 0 で終えた文字列の並びにする (終わりの 0 を含む)。
fn packed(list: &[Language], ids: bool) -> Vec<u16> {
    let mut units = Vec::new();
    for language in list {
        let text = if ids { format!("{:04X}", language.id) } else { language.name.clone() };
        units.extend(text.encode_utf16());
        units.push(0);
    }
    if list.is_empty() {
        units.push(0);
    }
    units.push(0);
    units
}

/// スレッドごとに置いた言語。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Preferred(BTreeMap<ThreadId, Vec<Language>>);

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

fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// UI の言語。
fn system_language(code_page: CodePage) -> Result<Language, Halt> {
    let id = locale_of(code_page);
    numbered(id).map(|known| Language { name: known.specific_name.to_owned(), id }).ok_or_else(|| refused(Kernel32Case::LanguageNeutralUnmeasured))
}

fn write_number(state: &mut Speaking<'_>, at: Va, value: usize) -> Result<(), Halt> {
    let value = u32::try_from(value).map_err(|_| refused(Kernel32Case::LanguageListTooLong))?;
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
        return Err(refused(Kernel32Case::LanguageFlagsUnmeasured));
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
                return Err(refused(Kernel32Case::LanguageFlagsUnmeasured));
            } else {
                merged(&own, &system_language(state.code_page)?, merge & MERGE_SYSTEM != 0).map_err(refused)?
            }
        }
    };
    let units = packed(&list, format == AS_ID);
    let [room] = state.guest.words(size)?;
    if buffer.get() == 0 && room != 0 {
        return Err(refused(Kernel32Case::LanguageNullBuffer));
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
        let text = state.guest.wide_string(Va::new(at), NAME_MOST)?.ok_or_else(|| refused(Kernel32Case::LanguageListTooLong))?;
        if text.is_empty() {
            break;
        }
        if texts.len() >= READ_MOST {
            return Err(refused(Kernel32Case::LanguageListTooLong));
        }
        let bytes = text.len().saturating_add(1).saturating_mul(2);
        at = u32::try_from(bytes).ok().map(|bytes| at.wrapping_add(bytes)).ok_or_else(|| refused(Kernel32Case::LanguageListTooLong))?;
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
        _ => return Err(refused(Kernel32Case::LanguageFlagsUnmeasured)),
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
