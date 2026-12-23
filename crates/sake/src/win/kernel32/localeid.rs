//! 地域の番号と名前の対応 (kernel32 の `LCIDToLocaleName`・`LocaleNameToLCID`・`ConvertDefaultLocale`・`GetSystemDefaultLocaleName`)。
//!
//! Windows 実機 (guest/localeids.golden・guest/localetab.golden) で測った:
//! - 番号と名前の表は、国の無い地域と並べ方の違う地域を含む。国の無い地域は、LOCALE_ALLOW_NEUTRAL_NAMES が無ければ既定の国の地域になる。
//! - 既定の地域を指す番号 ([`is_default`])・NULL の名前・`!x-sys-default-locale` は、設定の既定の地域。
//! - 名前は大文字と小文字を区別せず、表の名前では `_` は `-` と同じ。表に無い名前は、形が正しければ LOCALE_CUSTOM_UNSPECIFIED (0x1000)、正しくなければ誤り。
//! - 表に無い名前の `_` は、決まった所にしか置けない ([`joined`])。ただし正しいと一度答えた名前は覚えられ、その後は `-` を `_` にした名前も正しい (guest/localecache.golden)。
//! - 足りない入れ物には、入る所までの名前と終わりの 0 を書いて ERROR_INSUFFICIENT_BUFFER。GetSystemDefaultLocaleName は 5 単位より小さい入れ物には書かない。

#[cfg(kani)]
mod proofs;

use std::collections::BTreeSet;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;

use super::Kernel32;
use super::folders::Chars;
use super::localename::{default_locale_name, is_listed};
use super::lookup::read_units;
use super::names::NamePage;
use super::nls::default_locale;
use super::path::terminated;

/// 地域の番号の関数。
pub static APIS: [Api; 4] = [
    api!(Kernel32, "ConvertDefaultLocale", convert_default_locale),
    api!(Kernel32, "GetSystemDefaultLocaleName", get_system_default_locale_name),
    api!(Kernel32, "LCIDToLocaleName", lcid_to_locale_name),
    api!(Kernel32, "LocaleNameToLCID", locale_name_to_lcid),
];

/// 番号のある地域。
struct Numbered {
    /// 番号。
    id: u32,
    /// 名前。
    name: &'static str,
    /// 国のある地域の名前 (国のある地域なら自分)。
    specific_name: &'static str,
    /// [`Numbered::name`] の、国のある地域の番号。
    specific_id: u32,
}

/// 番号のある地域の、[`NUMBERED`] に無い書き方 (文字の種類を足した名前や、並べ方を区切りの後に書いた名前)。
struct Alias {
    /// 名前。
    name: &'static str,
    /// 国のある地域の番号。
    specific_id: u32,
    /// 国の無い名前を許すときの番号。
    id: u32,
}

include!(concat!(env!("OUT_DIR"), "/locale_ids_table.rs"));
include!(concat!(env!("OUT_DIR"), "/locale_alias_table.rs"));

/// LOCALE_ALLOW_NEUTRAL_NAMES。
const ALLOW_NEUTRAL: u32 = 0x0800_0000;
/// 番号の無い地域 (LOCALE_CUSTOM_UNSPECIFIED)。
const UNNUMBERED: u32 = 0x1000;
/// LOCALE_CUSTOM_DEFAULT。
const CUSTOM_DEFAULT: u32 = 0xC00;
/// 既定の地域を指す名前 (LOCALE_NAME_SYSTEM_DEFAULT)。
const SYSTEM_DEFAULT_NAME: &str = "!x-sys-default-locale";
/// 名前の部分の長さの上限 (RFC 5646)。
const SUBTAG_LIMIT: usize = 8;
/// 名前の長さの上限 (終わりの 0 を含めて LOCALE_NAME_MAX_LENGTH の 85。guest/localeform.golden の limit)。
const NAME_LIMIT: usize = 84;
/// GetSystemDefaultLocaleName が書き始める入れ物の大きさ。
const DEFAULT_ROOM: u32 = 5;

/// 番号 `id` が既定の地域を指すか。
///
/// # 契約
/// - 後: LOCALE_NEUTRAL・LOCALE_USER_DEFAULT・LOCALE_SYSTEM_DEFAULT・LOCALE_CUSTOM_DEFAULT・LOCALE_CUSTOM_UNSPECIFIED と、0x2000 から 0x4C00 までの 0x400 ごとの番号なら真 @kani(default_locale_ids) @test(sake::guests localetab::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> bool)]
const fn is_default(id: u32) -> bool {
    id.is_multiple_of(0x400) && (id <= UNNUMBERED || (0x2000 <= id && id <= 0x4C00))
}

/// 番号 `id` の地域。
///
/// # 契約
/// - 拒む: 表に無ければ `None`
/// - 後: 表の、番号の同じ地域 @test(sake::guests localetab::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32) -> Option<&Numbered>)]
fn numbered(id: u32) -> Option<&'static Numbered> {
    let index = NUMBERED.binary_search_by_key(&id, |known| known.id).ok()?;
    NUMBERED.get(index)
}

/// 名前の一つの単位を、比べる形にしたもの。
///
/// # 契約
/// - 後: ASCII の大文字は小文字、`_` は `-`、他はそのまま @kani(folded_name_units)
///
/// 篩型で絞らない: 字はどの値でも (写すだけ)
#[flux_rs::spec(fn(u16) -> u16)]
const fn folded(unit: u16) -> u16 {
    match unit {
        0x41..=0x5A => unit | 0x20,
        0x5F => 0x2D,
        _ => unit,
    }
}

/// 名前 `name` が ASCII の名前 `known` と同じか。
///
/// # 契約
/// - 後: 長さと、[`folded`] にした各単位が同じなら真 @test(names_ignore_case_and_joiner)
///
/// 篩型で絞らない: 切れ端はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(&[u16], &str) -> bool)]
fn same_name(name: &[u16], known: &str) -> bool {
    name.len() == known.len() && name.iter().zip(known.bytes()).all(|(unit, byte)| folded(*unit) == folded(u16::from(byte)))
}

/// 地域の名前を部分ごとに読んでいる所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    /// 名前の始め。
    Start,
    /// 言語の後。
    Language,
    /// 文字の種類の後。
    Script,
    /// 一文字の部分の後で、続きが要る。
    Single,
    /// 地域か、一文字の部分に続く部分の後で、どの部分も続けられる。
    Open,
}

/// `place` で、文字だけの (`letters`)、数字だけの (`digits`)、`len` 単位の部分を読んだ後の所。
///
/// # 契約
/// - 拒む: そこに置けない部分は `None` @kani(locale_name_places)
/// - 後: 始めは 1 文字か、2 か 3 文字の言語。言語の後は 4 文字の種類、言語か種類の後は 2 文字か 3 数字の地域か 1 文字。地域か 1 文字の後は 1 から [`SUBTAG_LIMIT`] 単位のどの部分でも (guest/localeform.golden の shape・longer) @kani(locale_name_places) @test(sake::guests localeform::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長さはどの値でも (比べるだけ)
#[flux_rs::spec(fn(Place, usize, bool, bool) -> Option<Place>)]
const fn next_place(place: Place, len: usize, letters: bool, digits: bool) -> Option<Place> {
    match (place, len) {
        (Place::Start | Place::Language | Place::Script, 1) if letters => Some(Place::Single),
        (Place::Start, 2 | 3) if letters => Some(Place::Language),
        (Place::Language, 4) if letters => Some(Place::Script),
        (Place::Language | Place::Script, 2) if letters => Some(Place::Open),
        (Place::Language | Place::Script, 3) if digits => Some(Place::Open),
        (Place::Single | Place::Open, 1..=SUBTAG_LIMIT) => Some(Place::Open),
        (Place::Start | Place::Language | Place::Script | Place::Single | Place::Open, _) => None,
    }
}

/// `place` までの部分の後に、区切り `joiner` を置けるか。
///
/// # 契約
/// - 後: `-` はどこにでも、`_` は一文字の部分か、国か、その後の部分の後にだけ置ける @kani(locale_name_joiners) @test(sake::guests localecache::the_default_host_matches_windows)
///
/// 篩型で絞らない: 区切りはどの値でも (比べるだけ)
#[flux_rs::spec(fn(Place, u16) -> bool)]
const fn joined(place: Place, joiner: u16) -> bool {
    joiner == 0x2D || joiner == 0x5F && matches!(place, Place::Single | Place::Open)
}

/// 表に無い名前 `name` が、地域の名前の形をしているか。
///
/// # 契約
/// - 後: [`NAME_LIMIT`] 単位以下で、[`joined`] の区切りで分けた ASCII の英数字の部分を始めから [`next_place`] で全て読め、一文字の部分で終わらなければ真 @test(unknown_names_need_the_tag_shape) @test(sake::guests localecache::the_default_host_matches_windows) @test(sake::guests localeform::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u16]) -> bool)]
fn well_formed(name: &[u16]) -> bool {
    if name.len() > NAME_LIMIT {
        return false;
    }
    let mut place = Place::Start;
    let mut at = 0_usize;
    for part in name.split(|unit| folded(*unit) == 0x2D) {
        let letters = part.iter().all(|unit| matches!(folded(*unit), 0x61..=0x7A));
        let digits = part.iter().all(|unit| matches!(*unit, 0x30..=0x39));
        if !part.iter().all(|unit| matches!(folded(*unit), 0x30..=0x39 | 0x61..=0x7A)) {
            return false;
        }
        let Some(next) = next_place(place, part.len(), letters, digits) else { return false };
        place = next;
        at = at.saturating_add(part.len());
        if name.get(at).is_some_and(|joiner| !joined(place, *joiner)) {
            return false;
        }
        at = at.saturating_add(1);
    }
    place != Place::Single
}

/// 正しい形と答えた、表に無い名前 ([`folded`] にした単位)。
#[derive(Debug, Default)]
pub(in crate::win) struct Accepted(BTreeSet<Vec<u16>>);

impl Accepted {
    /// 表に無い名前 `name` が正しいか。
    ///
    /// # 契約
    /// - 後: 形が正しい ([`well_formed`]) か、[`folded`] で同じ名前を前に正しいと答えていれば真で、名前を覚える @test(accepted_names_are_remembered) @test(sake::guests localecache::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
    #[flux_rs::spec(fn(&mut Accepted, &[u16]) -> bool)]
    fn accepts(&mut self, name: &[u16]) -> bool {
        let key: Vec<u16> = name.iter().map(|unit| folded(*unit)).collect();
        if self.0.contains(&key) {
            return true;
        }
        let good = well_formed(name);
        if good {
            self.0.insert(key);
        }
        good
    }
}

/// 名前 `name` の地域の番号。
///
/// # 契約
/// - 拒む: どの表にも無く、[`Accepted::accepts`] でない名前は `None`
/// - 後: 表の名前 (別の書き方を含む) は、`neutral` ならその番号、でなければ国のある地域の番号。番号の無い列挙される地域 ([`is_listed`]) と、表に無い正しい形の名前は [`UNNUMBERED`] @test(sake::guests localeids::the_default_host_matches_windows) @test(sake::guests localetab::the_default_host_matches_windows)
/// - 変える: accepted
///
/// 篩型で絞らない: 切れ端はどの長さでも (表を引くだけ)
#[flux_rs::spec(fn(&mut Accepted, &[u16], bool) -> Option<u32>)]
fn id_of(accepted: &mut Accepted, name: &[u16], neutral: bool) -> Option<u32> {
    if let Some(known) = NUMBERED.iter().find(|known| same_name(name, known.name)) {
        return Some(if neutral { known.id } else { known.specific_id });
    }
    match ALIASES.iter().find(|alias| same_name(name, alias.name)) {
        Some(alias) => Some(if neutral { alias.id } else { alias.specific_id }),
        // 番号の無い、列挙される地域は、表の名前なので `_` をどこにでも置ける。
        None if is_listed(name) => Some(UNNUMBERED),
        None => accepted.accepts(name).then_some(UNNUMBERED),
    }
}

/// `LocaleNameToLCID(名前, 旗)`。
///
/// # 契約
/// - 拒む: 長すぎる名前は `Unsupported`。読めなければアクセス違反の返事
/// - 後: NULL と `!x-sys-default-locale` は既定の地域の番号、他は [`id_of`] の番号で、最後のエラーは変えない。LOCALE_ALLOW_NEUTRAL_NAMES の他の旗と、形の正しくない名前は 0 と ERROR_INVALID_PARAMETER @test(sake::guests localeids::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn locale_name_to_lcid(ctx: &mut Ctx<'_, '_, Kernel32>, (name, flags): (u32, u32)) -> Result<Reply, End> {
    if flags & !ALLOW_NEUTRAL != 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let code_page = ctx.core().code_page;
    let name = match read_units(ctx, "LocaleNameToLCID", Chars::Wide, NamePage::ansi(code_page), name)? {
        Ok(name) => name,
        Err(reply) => return Ok(reply),
    };
    let found = match name.as_deref() {
        Some(name) if !same_name(name, SYSTEM_DEFAULT_NAME) => id_of(&mut ctx.dll_mut().accepted_names, name, flags != 0),
        Some(_) | None => Some(default_locale(ctx)),
    };
    match found {
        Some(id) => Ok(Reply::Return(id)),
        None => ctx.fail(WinError::INVALID_PARAMETER, 0),
    }
}

/// `LCIDToLocaleName(番号, 名前, 大きさ, 旗)`。
///
/// # 契約
/// - 拒む: 書けなければアクセス違反の返事
/// - 後: 大きさ 0 なら要る単位の数、収まれば名前と終わりの 0 を書いてその数を返し、最後のエラーは変えない。収まらなければ入る所まで書いて 0 と ERROR_INSUFFICIENT_BUFFER。LOCALE_ALLOW_NEUTRAL_NAMES の他の旗・表に無い番号・負の大きさ・大きさのある NULL の入れ物は 0 と ERROR_INVALID_PARAMETER @test(sake::guests localeids::the_default_host_matches_windows) @test(sake::guests localetab::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn lcid_to_locale_name(ctx: &mut Ctx<'_, '_, Kernel32>, (id, out, size, flags): (u32, u32, u32, u32)) -> Result<Reply, End> {
    let name = if is_default(id) {
        Some(default_locale_name(ctx.core().code_page))
    } else {
        numbered(id).map(|known| if flags == 0 { known.specific_name } else { known.name })
    };
    match name {
        Some(name) if flags & !ALLOW_NEUTRAL == 0 && size.cast_signed() >= 0 && (out != 0 || size == 0) => {
            if size == 0 {
                return needed("LCIDToLocaleName", name).map(Reply::Return);
            }
            write_name(ctx, "LCIDToLocaleName", name, out, size)
        }
        Some(_) | None => ctx.fail(WinError::INVALID_PARAMETER, 0),
    }
}

/// 名前 `name` と終わりの 0 の単位の数。
///
/// # 契約
/// - 拒む: 32 ビットを超える長さは `api` の `Unsupported`
/// - 後: 名前の長さに 1 を足した数 @test(sake::guests localeids::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの長さでも (数えるだけ)
#[flux_rs::spec(fn(&str, &str) -> Result<u32, End>)]
fn needed(api: &'static str, name: &str) -> Result<u32, End> {
    u32::try_from(name.len().saturating_add(1)).map_err(|_| unsupported(api, Kernel32Case::TextTooLong))
}

/// ASCII の名前 `name` を、0 でない `size` 単位の入れ物 `out` に書く。
///
/// # 契約
/// - 拒む: 書けなければアクセス違反の返事
/// - 後: 収まれば名前と終わりの 0 を書いてその数、収まらなければ `size` - 1 単位と終わりの 0 を書いて 0 と ERROR_INSUFFICIENT_BUFFER @test(sake::guests localeids::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの番地と長さはどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, &str, u32, u32) -> Result<Reply, End>)]
fn write_name(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: &str, out: u32, size: u32) -> Result<Reply, End> {
    let count = needed(api, name)?;
    let mut units: Vec<u16> = name.encode_utf16().collect();
    units.truncate(crate::guest::host_len(size.saturating_sub(1)));
    if let Err(reply) = ctx.write_or_raise(Va::new(out), &terminated(&units))? {
        return Ok(reply);
    }
    if count > size {
        return ctx.fail(WinError::INSUFFICIENT_BUFFER, 0);
    }
    Ok(Reply::Return(count))
}

/// `ConvertDefaultLocale(番号)`。
///
/// # 契約
/// - 拒む: なし
/// - 後: 既定の地域を指す番号は既定の地域の番号、国の無い地域は国のある地域の番号 (番号が無ければ LOCALE_CUSTOM_DEFAULT)、他はそのままの番号。最後のエラーは変えない @test(sake::guests localeids::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn convert_default_locale(ctx: &mut Ctx<'_, '_, Kernel32>, (id,): (u32,)) -> Result<Reply, End> {
    if is_default(id) {
        return Ok(Reply::Return(default_locale(ctx)));
    }
    Ok(Reply::Return(match numbered(id) {
        // 国のある地域に番号が無ければ LOCALE_CUSTOM_DEFAULT。
        Some(known) if known.specific_id == UNNUMBERED => CUSTOM_DEFAULT,
        Some(known) => known.specific_id,
        None => id,
    }))
}

/// `GetSystemDefaultLocaleName(名前, 大きさ)`。
///
/// # 契約
/// - 拒む: 書けなければ (NULL を含む) アクセス違反の返事
/// - 後: 収まれば既定の地域の名前と終わりの 0 を書いてその数を返し、最後のエラーは変えない。負の大きさは 0 と ERROR_INVALID_PARAMETER、5 単位より小さければ書かずに、収まらなければ入る所まで書いて 0 と ERROR_INSUFFICIENT_BUFFER @test(sake::guests localeids::the_default_host_matches_windows) @test(sake::guests rawptrk::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn get_system_default_locale_name(ctx: &mut Ctx<'_, '_, Kernel32>, (out, size): (u32, u32)) -> Result<Reply, End> {
    if size.cast_signed() < 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    if size < DEFAULT_ROOM {
        return ctx.fail(WinError::INSUFFICIENT_BUFFER, 0);
    }
    write_name(ctx, "GetSystemDefaultLocaleName", default_locale_name(ctx.core().code_page), out, size)
}

#[cfg(test)]
mod tests {
    use super::{Accepted, NUMBERED, id_of, numbered, same_name, well_formed};

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn names_ignore_case_and_joiner() {
        assert!(same_name(&units("EN_us"), "en-US"));
        assert!(same_name(&units("de-de-PHONEB"), "de-DE_phoneb"));
        assert!(!same_name(&units("en-U"), "en-US"));
        assert!(!same_name(&units("en US"), "en-US"));
    }

    /// 表の番号は増える順で、国のある地域の番号は表にあるか、番号の無い地域。名前からは番号へ戻る。
    #[test]
    fn numbered_locales_round_trip() {
        for pair in NUMBERED.windows(2) {
            assert!(pair[0].id < pair[1].id);
        }
        for known in &NUMBERED {
            assert_eq!(numbered(known.id).map(|found| found.name), Some(known.name));
            let own = id_of(&mut Accepted::default(), &units(known.name), true).unwrap();
            assert_eq!(numbered(own).map(|found| found.name), Some(known.name));
            assert_eq!(id_of(&mut Accepted::default(), &units(known.name), false), Some(known.specific_id));
        }
        // 番号の無い列挙される地域は、初めてでも `_` で書ける。
        assert_eq!(id_of(&mut Accepted::default(), &units("zh_Hans_HK"), false), Some(super::UNNUMBERED));
    }

    #[test]
    fn unknown_names_need_the_tag_shape() {
        for (name, good) in [("xx", true), ("xx-YY", true), ("a-b-c-d", true), ("", false), ("a", false), ("en-", false), ("-US", false), ("abcdefgh", false), ("en-US ", false), ("abcd", false), ("qq-abcd", true), ("qq-abcd-123", true), ("qq-1234", false), ("qq-abc", false), ("qq-1", false), ("qq-u", false), ("qq-u-1", true), ("1-ab", false), ("x-abcdefgh", true), ("x-abcdefghi", false), ("en-US-posix", true), ("en-US_posix", true), ("en_US_POSIX", false), ("en_US_posix", false), ("q_AB_posix", true), ("en-US-a_b_c", true), ("en-Latn_US", false), ("en-US-posix-a", true)] {
            assert_eq!(well_formed(&units(name)), good, "{name:?}");
        }
        for (count, good) in [(84, true), (85, false)] {
            let long: String = "qq-xz".chars().chain("-aaaaaaa".chars().cycle()).take(count).collect();
            assert_eq!(well_formed(&units(&long)), good, "{count}");
        }
    }

    #[test]
    fn accepted_names_are_remembered() {
        let mut accepted = Accepted::default();
        for (name, good) in [("qq_AB_posix", false), ("qq-AB-posix", true), ("QQ_ab_POSIX", true), ("qq_AC_posix", false), ("qq_AB", false), ("qq_AB_posix", true)] {
            assert_eq!(accepted.accepts(&units(name)), good, "{name:?}");
        }
    }
}
