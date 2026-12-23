//! 地域の名前の関数 (kernel32 の `GetUserDefaultLocaleName`・`EnumSystemLocalesEx`・`GetLocaleInfoEx`・`GetLocaleInfoW`)。
//!
//! 利用者の既定の地域は実行の設定の一つの地域 (932 は日本語 (日本)、1252 は英語 (米国)) で、その名前は ja-JP か en-US。
//! Windows 実機で測った規則 (guest/lcdump.golden の user_name.*): 収まれば終わりの 0 を含む単位の数を返し、最後のエラーは
//! 変えない。収まらなければ大きさ - 1 単位と終わりの 0 を書いて (0 なら何も書かずに) 0 と ERROR_CANNOT_COPY。
//!
//! EnumSystemLocalesEx (guest/localesex.golden): LOCALE_WINDOWS | LOCALE_SUPPLEMENTAL で、実機の 913 の地域を表の順に
//! (名前, 旗, lParam) で呼び戻す。国の無い地域の旗は 0x11、国のある地域と不変の地域 (空の名前) は 0x21。呼び戻しが
//! FALSE なら止めて TRUE。LOCALE_ALTERNATE_SORTS は並べ方だけが違う地域を表の順に呼び戻す (guest/localealt.golden)。NULL の呼び戻しは 0 と ERROR_INVALID_PARAMETER。最後のエラーは変えない。
//!
//! GetLocaleInfoEx (guest/localesex.golden の loc.*・info.*): 表の地域の名前は大文字と小文字を区別せず、値は表のもの
//! (LOCALE_SNAME は表の綴り)。NULL と !x-sys-default-locale は既定の地域。大きさ 0 は要る単位の数 (終わりの 0 を含む)
//! を返し、足りない入れ物は何も書かずに 0 と ERROR_INSUFFICIENT_BUFFER。LOCALE_RETURN_NUMBER の
//! LOCALE_IDEFAULTANSICODEPAGE は 32 ビットの値を 2 単位で書いて 2。知らない種類 (0x9999) は 0 と ERROR_INVALID_FLAGS。
//! 成功は最後のエラーを変えない。
//!
//! 既定の地域 (ja-JP・en-US) は、種類 0x1..0x7F・0x1000..0x1014 の全てを guest/localedef.golden の表で答える (文字列と
//! LOCALE_RETURN_NUMBER の数。無い組は ERROR_INVALID_FLAGS)。

use crate::guest::Va;
use crate::win::api::{Api, TRUE, api, unsupported};
use crate::win::callback::Arg;
use crate::win::cases::Kernel32Case;
use crate::win::kernel32::text_calls;
use crate::win::error::WinError;
use crate::win::Reply;
use crate::end::End;
use crate::run::CodePage;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 地域の名前の関数。
pub static APIS: [Api; 4] = [
    api!(Kernel32, "GetUserDefaultLocaleName", get_user_default_locale_name),
    api!(Kernel32, "EnumSystemLocalesEx", enum_system_locales_ex),
    api!(Kernel32, "GetLocaleInfoEx", get_locale_info_ex),
    api!(Kernel32, "GetLocaleInfoW", get_locale_info_w),
];

mod table;
use self::table::{ALTERNATES, DEFAULTS, Kind, NAMED};

/// 表の値の GetLocaleInfoEx の種類 (LOCALE_SENGLISHLANGUAGENAME・LOCALE_SENGLISHCOUNTRYNAME・LOCALE_SABBREVLANGNAME・
/// LOCALE_SABBREVCTRYNAME・LOCALE_IDEFAULTANSICODEPAGE・LOCALE_IDEFAULTCODEPAGE・LOCALE_SNAME・LOCALE_SISO639LANGNAME・
/// LOCALE_SISO3166CTRYNAME)。
const TYPES: [u32; 9] = [0x1001, 0x1002, 0x0003, 0x0007, 0x1004, 0x000B, 0x005C, 0x0059, 0x005A];
/// LOCALE_RETURN_NUMBER。
const RETURN_NUMBER: u32 = 0x2000_0000;
/// 数で問えると測った種類 (LOCALE_IDEFAULTANSICODEPAGE)。
const NUMBER_TYPES: [u32; 1] = [0x1004];
/// 実機で ERROR_INVALID_FLAGS と測った種類。
const BAD_TYPES: [u32; 1] = [0x9999];
/// 既定の地域を指す名前 (LOCALE_NAME_SYSTEM_DEFAULT)。
const SYSTEM_DEFAULT_NAME: &str = "!x-sys-default-locale";
/// 測った EnumSystemLocalesEx の旗 (LOCALE_WINDOWS | LOCALE_SUPPLEMENTAL)。
const WINDOWS_AND_SUPPLEMENTAL: u32 = 0x3;
/// 測った EnumSystemLocalesEx の旗 (LOCALE_ALTERNATE_SORTS)。
const ALTERNATE_SORTS: u32 = 0x4;

/// 地域の種類の、呼び戻しへ渡す旗。
///
/// # 契約
/// - 後: 国の無い地域は LOCALE_WINDOWS | LOCALE_NEUTRALDATA (0x11)、国のある地域は LOCALE_WINDOWS | LOCALE_SPECIFICDATA (0x21) (guest/localesex.golden の loc.*) @kani(locale_kind_flags)
#[flux_rs::sig(fn(Kind) -> u32{v: v == 0x11 || v == 0x21})]
const fn kind_flags(kind: Kind) -> u32 {
    match kind {
        Kind::Neutral => 0x11,
        Kind::Specific => 0x21,
    }
}

/// UTF-16 にして終わりの 0 を足したバイト。
///
/// # 契約
/// - 後: 各文字の UTF-16 の単位を小さい端で並べ、2 バイトの 0 で終える @test(sake::guests localesex::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字列はどの長さでも (並べるだけ)
#[flux_rs::sig(fn(&str) -> Vec<u8>)]
fn wide_bytes(text: &str) -> Vec<u8> {
    text.encode_utf16().chain(core::iter::once(0)).flat_map(u16::to_le_bytes).collect()
}

/// `EnumSystemLocalesEx(呼び戻し, 旗, lParam, 予約)`。
///
/// # 契約
/// - 拒む: LOCALE_WINDOWS | LOCALE_SUPPLEMENTAL か LOCALE_ALTERNATE_SORTS でない旗と NULL でない予約は `Unsupported`
/// - 後: 表の地域 (LOCALE_ALTERNATE_SORTS なら並べ方だけが違う地域) を順に (名前, 旗, lParam) で呼び戻し、FALSE が返るか尽きれば TRUE。NULL の呼び戻しは 0 と ERROR_INVALID_PARAMETER。最後のエラーは変えない (guest/localesex.golden の all・stop・null) @test(sake::guests localesex::the_default_host_matches_windows) @test(sake::guests localealt::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn enum_system_locales_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (proc, flags, lparam, reserved): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "EnumSystemLocalesEx";
    if flags != WINDOWS_AND_SUPPLEMENTAL && flags != ALTERNATE_SORTS {
        return Err(unsupported(API, Kernel32Case::UnmeasuredLocaleFlags));
    }
    if reserved != 0 {
        return Err(unsupported(API, Kernel32Case::ReservedLocaleArgument));
    }
    if proc == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let call = |name: &str, given: u32| vec![Arg::Block(wide_bytes(name)), Arg::Value(given), Arg::Value(lparam)];
    let calls: Vec<Vec<Arg>> = if flags == ALTERNATE_SORTS {
        ALTERNATES.iter().map(|&(name, given)| call(name, given)).collect()
    } else {
        NAMED.iter().map(|named| call(named.name, kind_flags(named.kind))).collect()
    };
    Ok(text_calls::next_call(proc, calls).unwrap_or(Reply::Return(TRUE)))
}

/// コードページの設定の利用者の既定の地域の名前。
///
/// # 契約
/// - 後: 932 (日本語) なら ja-JP、1252 (西欧) なら en-US @kani(default_locale_names)
#[flux_rs::sig(fn(CodePage) -> &str)]
pub(super) const fn default_locale_name(code_page: CodePage) -> &'static str {
    match code_page {
        CodePage::Japanese => "ja-JP",
        CodePage::Western => "en-US",
    }
}

/// `GetUserDefaultLocaleName(名前, 大きさ)`。
///
/// # 契約
/// - 拒む: 書けなければアクセス違反の返事。負の大きさは `Unsupported`
/// - 後: 大きさ (単位) に名前と終わりの 0 が収まれば書いて、0 を含む単位の数を返す (最後のエラーは変えない)。収まらなければ大きさ - 1 単位と 0 を書いて (0 なら何も書かずに) 0 と ERROR_CANNOT_COPY (guest/lcdump.golden の user_name.*) @test(sake::guests lcdump::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn get_user_default_locale_name(ctx: &mut Ctx<'_, '_, Kernel32>, (name, size): (u32, u32)) -> Result<Reply, End> {
    let mut units: Vec<u16> = default_locale_name(ctx.core().code_page).encode_utf16().collect();
    units.push(0);
    let count = u32::try_from(units.len()).map_err(|_| crate::win::state("地域の名前の長さ"))?;
    let Ok(room) = usize::try_from(size.cast_signed()) else { return Err(unsupported("GetUserDefaultLocaleName", Kernel32Case::NegativeLocaleNameSize)) };
    let fits = room >= units.len();
    if room > 0 {
        // 収まらなければ size - 1 単位と終わりの 0 (guest/lcdump.golden の user_name.short)。
        units.truncate(room.saturating_sub(1).min(units.len().saturating_sub(1)));
        units.push(0);
        let bytes: Vec<u8> = crate::guest::le_bytes(&units);
        if let Err(reply) = ctx.write_or_raise(Va::new(name), &bytes)? {
            return Ok(reply);
        }
    }
    if !fits {
        return ctx.fail(WinError::CANNOT_COPY, 0);
    }
    Ok(Reply::Return(count))
}

/// GetLocaleInfoEx の種類の問い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Request {
    /// 表の `index` 番目の値の文字列。
    Text(usize),
    /// 表の `index` 番目の値の 32 ビットの数 (LOCALE_RETURN_NUMBER)。
    Number(usize),
    /// 実機で ERROR_INVALID_FLAGS と測った種類。
    Bad,
    /// 測っていない種類。
    Unmeasured,
}

/// 種類 `lctype` の問い。
///
/// # 契約
/// - 後: [`TYPES`] の種類は文字列、LOCALE_RETURN_NUMBER と [`NUMBER_TYPES`] の組は数、[`BAD_TYPES`] は誤り、他は測っていない @kani(locale_info_requests)
///
/// 篩型で絞らない: 種類はどの値でも (表と比べて分けるだけ)
#[flux_rs::sig(fn(u32) -> Request)]
fn request_of(lctype: u32) -> Request {
    let number = lctype & RETURN_NUMBER != 0;
    let base = lctype & !RETURN_NUMBER;
    let Some(index) = TYPES.iter().position(|known| *known == base) else {
        return if BAD_TYPES.contains(&lctype) { Request::Bad } else { Request::Unmeasured };
    };
    match (number, NUMBER_TYPES.contains(&base)) {
        (false, _) => Request::Text(index),
        (true, true) => Request::Number(index),
        (true, false) => Request::Unmeasured,
    }
}

/// LOCALE_RETURN_NUMBER の 32 ビットの数を書く 2 単位 (小さい端から)。
///
/// # 契約
/// - 後: 下位 16 ビット、上位 16 ビットの順の 2 単位 @test(sake::guests localedef::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (並べるだけ)
#[flux_rs::sig(fn(u32) -> Vec<u16>)]
fn number_units(value: u32) -> Vec<u16> {
    let [a, b, c, d] = value.to_le_bytes();
    vec![u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d])]
}

/// 既定の地域の表 (guest/localedef.golden) の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Defaulted {
    /// 文字列の値。
    Text(&'static str),
    /// LOCALE_RETURN_NUMBER の数。
    Number(u32),
    /// 実機で ERROR_INVALID_FLAGS と測った組。
    Bad,
    /// 測っていない地域か種類か旗。
    Unmeasured,
}

/// 地域 `name` と種類 `lctype` の、既定の地域の表の答え。
///
/// # 契約
/// - 後: 表の地域 (ja-JP・en-US) と、LOCALE_RETURN_NUMBER の他の旗の無い表の種類なら、その値か数 (無ければ `Bad`)。他は `Unmeasured` @test(sake::guests localedef::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類はどの値でも (表と比べて分けるだけ)
#[flux_rs::sig(fn(&str, u32) -> Defaulted)]
fn defaulted(name: &str, lctype: u32) -> Defaulted {
    let number = lctype & RETURN_NUMBER != 0;
    let base = lctype & !RETURN_NUMBER;
    answer_of(DEFAULTS.iter().find(|entry| entry.lctype == base && entry.name == name), number)
}

/// 表の行 `entry` (無ければ `None`) と LOCALE_RETURN_NUMBER の有無 `number` の答え。
///
/// # 契約
/// - 後: 行が無ければ `Unmeasured`。数を問えば行の数 (無ければ `Bad`)、文字列を問えば行の文字列 (無ければ `Bad`) @test(sake::guests localedef::the_default_host_matches_windows) @kani(locale_default_lookup)
///
/// 篩型で絞らない: 行はどの値でも (欄を選ぶだけ)
#[flux_rs::sig(fn(Option<&table::Defaulted>, bool) -> Defaulted)]
const fn answer_of(entry: Option<&table::Defaulted>, number: bool) -> Defaulted {
    let Some(entry) = entry else {
        return Defaulted::Unmeasured;
    };
    match (number, entry.text, entry.number) {
        (false, Some(text), _) => Defaulted::Text(text),
        (true, _, Some(value)) => Defaulted::Number(value),
        (false, None, _) | (true, _, None) => Defaulted::Bad,
    }
}

/// GetLocaleInfoEx の名前 `name` (`None` は NULL) の表の地域。
///
/// # 契約
/// - 拒む: 表に無い名前は `None`
/// - 後: NULL と !x-sys-default-locale は既定の地域、他は大文字と小文字を区別せずに表で引いたもの。表に無ければ `None` @test(sake::guests localesex::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの文字列でも (表で引くだけ)
#[flux_rs::sig(fn(Option<&str>, CodePage) -> Option<&table::Named>)]
fn named_locale(name: Option<&str>, code_page: CodePage) -> Option<&'static table::Named> {
    let wanted = match name {
        Some(text) if !text.eq_ignore_ascii_case(SYSTEM_DEFAULT_NAME) => text,
        Some(_) | None => default_locale_name(code_page),
    };
    NAMED.iter().find(|named| named.name.eq_ignore_ascii_case(wanted))
}

/// 名前の区切りを `-` に揃えたバイト。
///
/// # 契約
/// - 後: `_` は `-`、他はそのまま @test(sake::guests dwlocale::the_default_host_matches_windows)
#[flux_rs::sig(fn(u8) -> u8{v: v != 0x5F})]
const fn joint(byte: u8) -> u8 {
    if byte == 0x5F { 0x2D } else { byte }
}

/// 名前 `key` (UTF-16) が表 (EnumSystemLocalesEx の列挙。並べ方だけが違う地域を含む) にあるか。`-` と `_` は同じ区切りとして比べる。
///
/// # 契約
/// - 後: 大文字と小文字を区別せずに、表のどれかと同じなら真 @test(sake::guests dwlocale::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの並びでも (表と比べるだけ)
#[flux_rs::spec(fn(&[u16]) -> bool)]
pub(in crate::win) fn is_listed(key: &[u16]) -> bool {
    let same = |name: &str| name.len() == key.len() && name.bytes().zip(key).all(|(known, unit)| u8::try_from(*unit).is_ok_and(|unit| joint(known).eq_ignore_ascii_case(&joint(unit))));
    NAMED.iter().any(|named| same(named.name)) || ALTERNATES.iter().any(|&(name, _)| same(name))
}

/// `GetLocaleInfoEx(名前, 種類, 入れ物, 大きさ)`。
///
/// # 契約
/// - 拒む: 表に無い名前、測っていない種類、負の大きさ、大きさ 0 で NULL でない入れ物、ASCII でないか長すぎる名前は `Unsupported`。読めないか書けなければアクセス違反の返事
/// - 後: 大きさ 0 なら要る単位の数。収まれば値 (文字列は終わりの 0 まで、数は 2 単位) を書いてその数。足りなければ何も書かずに 0 と ERROR_INSUFFICIENT_BUFFER、測った誤った種類は 0 と ERROR_INVALID_FLAGS。成功は最後のエラーを変えない (guest/localesex.golden の loc.*・info.*) @test(sake::guests localesex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn get_locale_info_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (name, lctype, data, size): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetLocaleInfoEx";
    let text = if name == 0 {
        None
    } else {
        match super::library::read_wide_name(ctx, API, Va::new(name))? {
            Ok(text) => Some(text),
            Err(reply) => return Ok(reply),
        }
    };
    let named = named_locale(text.as_deref(), ctx.core().code_page).ok_or(unsupported(API, Kernel32Case::UnmeasuredLocaleName))?;
    locale_answer(ctx, API, named, (lctype, data, size))
}

/// `GetLocaleInfoW(LCID, 種類, 入れ物, 大きさ)`: 地域の番号の名前の GetLocaleInfoEx と同じ答え (guest/localedef.golden の
/// wsame.*・wshort.*)。
///
/// # 契約
/// - 拒む: 0x411・0x409・LOCALE_USER_DEFAULT・LOCALE_SYSTEM_DEFAULT・0 でない地域 (Windows で測っていない) と、GetLocaleInfoEx の拒むものは `Unsupported`。書けなければアクセス違反の返事
/// - 後: 日本語 (日本) は ja-JP、英語 (米国) は en-US、既定は既定の地域の名前の GetLocaleInfoEx と同じ答え @test(sake::guests localedef::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn get_locale_info_w(ctx: &mut Ctx<'_, '_, Kernel32>, (locale, lctype, data, size): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetLocaleInfoW";
    let code_page = ctx.core().code_page;
    let name = lcid_name(locale, code_page).ok_or(unsupported(API, Kernel32Case::UnmeasuredLocaleId))?;
    let named = named_locale(Some(name), code_page).ok_or(crate::win::state("表に無い既定の地域"))?;
    locale_answer(ctx, API, named, (lctype, data, size))
}

/// GetLocaleInfoW の地域の番号の、GetLocaleInfoEx の名前 (既定の二つはコードページの設定 `code_page` の既定の地域)。
///
/// # 契約
/// - 拒む: 0x411・0x409・0x400・0x800・0 でなければ `None`
/// - 後: 0x411 は ja-JP、0x409 は en-US、LOCALE_USER_DEFAULT・LOCALE_SYSTEM_DEFAULT・0 は既定の地域の名前 (guest/localedef.golden の wsame.0000) @test(sake::guests localedef::the_default_host_matches_windows) @kani(locale_id_names)
///
/// 篩型で絞らない: 番号はどの値でも (表と比べるだけ)
#[flux_rs::sig(fn(u32, CodePage) -> Option<&str>)]
const fn lcid_name(locale: u32, code_page: CodePage) -> Option<&'static str> {
    match locale {
        0x411 => Some("ja-JP"),
        0x409 => Some("en-US"),
        0 | 0x400 | 0x800 => Some(default_locale_name(code_page)),
        _ => None,
    }
}

/// 地域 `named` の種類 `lctype` の値を、入れ物 `data` (大きさ `size` 単位) へ GetLocaleInfoEx の約束で書く。
///
/// # 契約
/// - 拒む: 測っていない種類、負の大きさ、大きさ 0 で NULL でない入れ物は `Unsupported`。書けなければアクセス違反の返事
/// - 後: 大きさ 0 なら要る単位の数。収まれば値を書いてその数。足りなければ何も書かずに 0 と ERROR_INSUFFICIENT_BUFFER、誤った種類は 0 と ERROR_INVALID_FLAGS。成功は最後のエラーを変えない @test(sake::guests localesex::the_default_host_matches_windows) @test(sake::guests localedef::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの番地と長さはどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, &table::Named, (u32, u32, u32)) -> Result<Reply, End>)]
fn locale_answer(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, named: &table::Named, (lctype, data, size): (u32, u32, u32)) -> Result<Reply, End> {
    let units: Vec<u16> = match request_of(lctype) {
        Request::Bad => return ctx.fail(WinError::INVALID_FLAGS, 0),
        Request::Unmeasured => match defaulted(named.name, lctype) {
            Defaulted::Text(text) => text.encode_utf16().chain(core::iter::once(0)).collect(),
            Defaulted::Number(value) => number_units(value),
            Defaulted::Bad => return ctx.fail(WinError::INVALID_FLAGS, 0),
            Defaulted::Unmeasured => return Err(unsupported(api, Kernel32Case::UnmeasuredLocaleInfoType)),
        },
        Request::Text(index) => named.values.get(index).ok_or(crate::win::state("表の値の番号"))?.encode_utf16().chain(core::iter::once(0)).collect(),
        Request::Number(index) => {
            let value: u32 = named.values.get(index).ok_or(crate::win::state("表の値の番号"))?.parse().map_err(|_| crate::win::state("表の数の値"))?;
            number_units(value)
        }
    };
    let count = u32::try_from(units.len()).map_err(|_| crate::win::state("値の長さ"))?;
    let Ok(room) = usize::try_from(size.cast_signed()) else { return Err(unsupported(api, Kernel32Case::NegativeLocaleNameSize)) };
    if room == 0 {
        if data != 0 {
            return Err(unsupported(api, Kernel32Case::NullBufferAnySize));
        }
        return Ok(Reply::Return(count));
    }
    if room < units.len() {
        return ctx.fail(WinError::INSUFFICIENT_BUFFER, 0);
    }
    let bytes: Vec<u8> = crate::guest::le_bytes(&units);
    if let Err(reply) = ctx.write_or_raise(Va::new(data), &bytes)? {
        return Ok(reply);
    }
    Ok(Reply::Return(count))
}

#[cfg(kani)]
mod proofs;
