//! 地域の名前の関数 (kernel32 の `GetUserDefaultLocaleName`・`EnumSystemLocalesEx`・`GetLocaleInfoEx`)。
//!
//! 利用者の既定の地域は実行の設定の一つの地域 (932 は日本語 (日本)、1252 は英語 (米国)) で、その名前は ja-JP か en-US。
//! Windows 実機で測った規則 (guest/lcdump.golden の user_name.*): 収まれば終わりの 0 を含む単位の数を返し、最後のエラーは
//! 変えない。収まらなければ大きさ - 1 単位と終わりの 0 を書いて (0 なら何も書かずに) 0 と ERROR_CANNOT_COPY。
//!
//! EnumSystemLocalesEx (guest/localesex.golden): LOCALE_WINDOWS | LOCALE_SUPPLEMENTAL で、実機の 913 の地域を表の順に
//! (名前, 旗, lParam) で呼び戻す。国の無い地域の旗は 0x11、国のある地域と不変の地域 (空の名前) は 0x21。呼び戻しが
//! FALSE なら止めて TRUE。NULL の呼び戻しは 0 と ERROR_INVALID_PARAMETER。最後のエラーは変えない。
//!
//! GetLocaleInfoEx (guest/localesex.golden の loc.*・info.*): 表の地域の名前は大文字と小文字を区別せず、値は表のもの
//! (LOCALE_SNAME は表の綴り)。NULL と !x-sys-default-locale は既定の地域。大きさ 0 は要る単位の数 (終わりの 0 を含む)
//! を返し、足りない入れ物は何も書かずに 0 と ERROR_INSUFFICIENT_BUFFER。LOCALE_RETURN_NUMBER の
//! LOCALE_IDEFAULTANSICODEPAGE は 32 ビットの値を 2 単位で書いて 2。知らない種類 (0x9999) は 0 と ERROR_INVALID_FLAGS。
//! 成功は最後のエラーを変えない。

use crate::guest::Va;
use crate::win::abi::{self, Guest};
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
pub static APIS: [Api; 3] = [
    api!(Kernel32, "GetUserDefaultLocaleName", get_user_default_locale_name),
    api!(Kernel32, "EnumSystemLocalesEx", enum_system_locales_ex),
    api!(Kernel32, "GetLocaleInfoEx", get_locale_info_ex),
];

mod table;
use table::{Kind, NAMED};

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
/// - 拒む: LOCALE_WINDOWS | LOCALE_SUPPLEMENTAL でない旗と NULL でない予約は `Unsupported`
/// - 後: 表の地域を順に (名前, 旗, lParam) で呼び戻し、FALSE が返るか尽きれば TRUE。NULL の呼び戻しは 0 と ERROR_INVALID_PARAMETER。最後のエラーは変えない (guest/localesex.golden の all・stop・null) @test(sake::guests localesex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn enum_system_locales_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (proc, flags, lparam, reserved): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "EnumSystemLocalesEx";
    if flags != WINDOWS_AND_SUPPLEMENTAL {
        return Err(unsupported(API, Kernel32Case::UnmeasuredLocaleFlags));
    }
    if reserved != 0 {
        return Err(unsupported(API, Kernel32Case::ReservedLocaleArgument));
    }
    if proc == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let calls: Vec<Vec<Arg>> = NAMED.iter().map(|named| vec![Arg::Block(wide_bytes(named.name)), Arg::Value(kind_flags(named.kind)), Arg::Value(lparam)]).collect();
    Ok(text_calls::next_call(proc, calls).unwrap_or(Reply::Return(TRUE)))
}

/// コードページの設定の利用者の既定の地域の名前。
///
/// # 契約
/// - 後: 932 (日本語) なら ja-JP、1252 (西欧) なら en-US @kani(default_locale_names)
#[flux_rs::sig(fn(CodePage) -> &str)]
const fn default_locale_name(code_page: CodePage) -> &'static str {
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
        let bytes: Vec<u8> = units.iter().flat_map(|unit| unit.to_le_bytes()).collect();
        let at = ctx.at();
        if let Err(reply) = abi::write_bytes(ctx.process(), ctx.env(), Va::new(name), &bytes).or_raise(at)? {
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
    let units: Vec<u16> = match request_of(lctype) {
        Request::Bad => return ctx.fail(WinError::INVALID_FLAGS, 0),
        Request::Unmeasured => return Err(unsupported(API, Kernel32Case::UnmeasuredLocaleInfoType)),
        Request::Text(index) => named.values.get(index).ok_or(crate::win::state("表の値の番号"))?.encode_utf16().chain(core::iter::once(0)).collect(),
        Request::Number(index) => {
            let value: u32 = named.values.get(index).ok_or(crate::win::state("表の値の番号"))?.parse().map_err(|_| crate::win::state("表の数の値"))?;
            let [a, b, c, d] = value.to_le_bytes();
            vec![u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d])]
        }
    };
    let count = u32::try_from(units.len()).map_err(|_| crate::win::state("値の長さ"))?;
    let Ok(room) = usize::try_from(size.cast_signed()) else { return Err(unsupported(API, Kernel32Case::NegativeLocaleNameSize)) };
    if room == 0 {
        if data != 0 {
            return Err(unsupported(API, Kernel32Case::NullBufferAnySize));
        }
        return Ok(Reply::Return(count));
    }
    if room < units.len() {
        return ctx.fail(WinError::INSUFFICIENT_BUFFER, 0);
    }
    let bytes: Vec<u8> = units.iter().flat_map(|unit| unit.to_le_bytes()).collect();
    let at = ctx.at();
    if let Err(reply) = abi::write_bytes(ctx.process(), ctx.env(), Va::new(data), &bytes).or_raise(at)? {
        return Ok(reply);
    }
    Ok(Reply::Return(count))
}

#[cfg(kani)]
mod proofs;
