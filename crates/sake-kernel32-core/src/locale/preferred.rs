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

use sake_ordered::BTreeMap;
use sake_save::Save;

use kome::ThreadId;

use super::{NUMBERED, Numbered, numbered};
use crate::region::RegionCase;

mod calls;
#[cfg(test)]
mod tests;

pub use self::calls::{Speaking, get_system_preferred, get_thread_preferred, get_thread_ui_language, set_thread_preferred};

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
    pub fn neutral(&self) -> Result<Option<Self>, RegionCase> {
        let Some((language, rest)) = self.name.split_once('-') else { return Ok(None) };
        let plain = rest.len() == 2 && language != "zh";
        if !plain && self.name != "zh-Hans" {
            return Err(RegionCase::LanguageNeutralUnmeasured);
        }
        match NUMBERED.iter().find(|known| known.name == language) {
            Some(known) => Ok(Some(Self::of(known))),
            None => Err(RegionCase::LanguageNeutralUnmeasured),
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
pub fn merged(own: &[Language], system: &Language, neutrals: bool) -> Result<Vec<Language>, RegionCase> {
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
