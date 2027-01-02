//! 暦の情報の列挙 (kernel32 の `EnumCalendarInfoA`)。
//!
//! 文字列は Windows 実機で測った表 ([`TEXTS`]、英語版 Windows の guest/calinfo.golden)。扱う地域は英語 (米国、
//! 0x0409) と日本語 (日本、0x0411) で、LOCALE_USER_DEFAULT・LOCALE_SYSTEM_DEFAULT・0 は実行の設定の既定の ANSI
//! コードページの地域 (932 なら日本語、1252 なら英語)。
//!
//! 測った規則 (guest/calinfo.c):
//! - 地域の暦は英語 (米国) がグレゴリオ暦 1・2、日本語 (日本) が 1・和暦 3・2 (ENUM_ALL_CALENDARS はこの順に、
//!   暦ごとの文字列を続けて渡す)。地域に無い暦は ERROR_INVALID_PARAMETER。
//! - 種類は 1 から 0x37 (CAL_SABBREVDAYNAME7 まで)。他の種類 (0・0x38 から 0x3F・0x1000) は ERROR_INVALID_FLAGS で、
//!   暦の誤りより先に調べる。
//! - NULL の呼び戻しと、予約のビット (20 から 31) のある地域は ERROR_INVALID_PARAMETER。
//! - 文字列は地域の ANSI コードページ (英語は 1252、日本語は 932) のバイト。CAL_USE_CP_ACP と CAL_RETURN_NUMBER は
//!   既定の ANSI コードページのバイト (英語版 Windows では和暦の漢字が一文字ずつ `?` になる)。CAL_NOUSEROVERRIDE は
//!   何も変えない (sake に利用者の上書きは無い)。
//! - 呼び戻しが 0 を返すと、残りの暦も含めてそこで止まる。値は止まっても TRUE。成功は最後のエラーを変えない。
//! - 和暦の元号 (CAL_IYEAROFFSETRANGE・CAL_SERASTRING) をプロセスで初めて読む問い合わせは、最後のエラーを 0 にする。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_core::end::Broken;
use sake_winapi::args::{LocaleNumber, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::invoke::{Argument, Invoke, Reporting, Returned};
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::word::TRUE;

use super::calendar::{KINDS, Region, TEXTS};
use super::calls::DateTexts;
use crate::callbacks::{Callbacks, Endings};
use crate::cases::Kernel32Case;
use crate::codepage::CodePage;
use crate::codepage::cp932::{self, Encoded};
use crate::thread::frames::Clear;

/// 全ての暦 (ENUM_ALL_CALENDARS)。
const ALL_CALENDARS: u32 = 0xFFFF_FFFF;
/// 和暦。
const JAPANESE_CALENDAR: u32 = 3;
/// CAL_NOUSEROVERRIDE。
const NO_USER_OVERRIDE: u32 = 0x8000_0000;
/// CAL_USE_CP_ACP。
const USE_CP_ACP: u32 = 0x4000_0000;
/// CAL_RETURN_NUMBER。
const RETURN_NUMBER: u32 = 0x2000_0000;
/// 測っていない旗のビット (28)。
const UNMEASURED_FLAG: u32 = 0x1000_0000;
/// 英語 (米国)。
const EN_US: u32 = 0x0409;
/// 日本語 (日本)。
const JA_JP: u32 = 0x0411;
/// 地域の番号の予約のビット (20 から 31)。
const RESERVED_LOCALE_BITS: u32 = 0xFFF0_0000;

/// 地域の暦 (ENUM_ALL_CALENDARS で渡す順)。
///
/// # 契約
/// - 後: 英語は 1・2、日本語は 1・3・2 (guest/calinfo.golden の ENUM_ALL_CALENDARS) @kani(calendar_request_rules)
const fn calendars(region: Region) -> &'static [u32] {
    match region {
        Region::English => &[1, 2],
        Region::Japanese => &[1, 3, 2],
    }
}

/// 暦の番号 `calendar` (ENUM_ALL_CALENDARS なら地域の全ての暦) で列挙する暦。
///
/// # 契約
/// - 拒む: 地域に無い暦は `None`
/// - 後: ENUM_ALL_CALENDARS は `calendars`、地域の暦ならその一つ @kani(calendar_request_rules)
const fn selected(region: Region, calendar: u32) -> Option<&'static [u32]> {
    match (region, calendar) {
        (_, ALL_CALENDARS) => Some(calendars(region)),
        (Region::English | Region::Japanese, 1) => Some(&[1]),
        (Region::English | Region::Japanese, 2) => Some(&[2]),
        (Region::Japanese, JAPANESE_CALENDAR) => Some(&[JAPANESE_CALENDAR]),
        (Region::English | Region::Japanese, _) => None,
    }
}

/// 地域の ANSI コードページ。
///
/// # 契約
/// - 後: 英語は 1252 (西欧)、日本語は 932 @kani(calendar_request_rules)
const fn code_page(region: Region) -> CodePage {
    match region {
        Region::English => CodePage::Western,
        Region::Japanese => CodePage::Japanese,
    }
}

/// 引数から決まる列挙。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Request {
    /// 呼び戻しを呼ばずに 0 とこのエラーで終わる。
    Refused(WinError),
    /// Windows で測っていない組み合わせ。
    Unmeasured(Kernel32Case),
    /// 列挙する。
    Enumerate(Query),
}

/// 列挙する地域・暦・種類・コードページ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Query {
    /// 地域。
    region: Region,
    /// 暦 (一つか、地域の全ての暦)。
    calendars: &'static [u32],
    /// 種類 (1..=0x37)。
    kind: usize,
    /// 文字列のコードページ。
    code_page: CodePage,
}

/// 地域の番号が指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Locale {
    /// 表の地域。
    Known(Region),
    /// 予約のビットがある (ERROR_INVALID_PARAMETER)。
    Invalid,
    /// 表に無い地域。
    Unmeasured,
}

/// 地域の番号 `locale` が、既定の ANSI コードページ `acp` の実行で指すもの。
///
/// # 契約
/// - 後: 0x409 は英語、0x411 は日本語、既定 (0x400・0x800・0) は `acp` の地域、予約のビットがあれば無効、他は表に無い @kani(calendar_request_rules)
const fn locale_of(locale: u32, acp: CodePage) -> Locale {
    match locale {
        EN_US => Locale::Known(Region::English),
        JA_JP => Locale::Known(Region::Japanese),
        // LOCALE_USER_DEFAULT・LOCALE_SYSTEM_DEFAULT・LOCALE_NEUTRAL。
        0x0400 | 0x0800 | 0 => Locale::Known(match acp {
            CodePage::Japanese => Region::Japanese,
            CodePage::Western => Region::English,
        }),
        _ if locale & RESERVED_LOCALE_BITS != 0 => Locale::Invalid,
        _ => Locale::Unmeasured,
    }
}

/// 呼び戻しのアドレス `proc`・地域 `locale`・暦 `calendar`・種類 `kind` (旗を含む) の列挙を、既定の ANSI
/// コードページ `acp` の実行で決める。
///
/// # 契約
/// - 後: 誤りの順は Windows 実機と同じ (種類の ERROR_INVALID_FLAGS が暦の ERROR_INVALID_PARAMETER より先)。NULL の呼び戻しと予約のビットのある地域は ERROR_INVALID_PARAMETER。それらと種類の誤りの組み合わせ、測っていない旗、表に無い地域は測っていない。文字列は CAL_USE_CP_ACP・CAL_RETURN_NUMBER なら `acp`、さもなければ地域のコードページ @kani(calendar_request_rules)
fn request_of(proc: u32, locale: u32, calendar: u32, kind: u32, acp: CodePage) -> Request {
    if kind & UNMEASURED_FLAG != 0 {
        return Request::Unmeasured(Kernel32Case::CalendarFlagUnmeasured);
    }
    let base = Clear { flags: kind, mask: NO_USER_OVERRIDE | USE_CP_ACP | RETURN_NUMBER }.apply();
    let place = locale_of(locale, acp);
    let Some(index) = usize::try_from(base).ok().filter(|index| (1..=KINDS).contains(index)) else {
        return match place {
            Locale::Known(_) if proc != 0 => Request::Refused(WinError::INVALID_FLAGS),
            Locale::Known(_) | Locale::Invalid | Locale::Unmeasured => Request::Unmeasured(Kernel32Case::CalendarErrorOrderUnmeasured),
        };
    };
    if proc == 0 {
        return Request::Refused(WinError::INVALID_PARAMETER);
    }
    let region = match place {
        Locale::Known(region) => region,
        Locale::Invalid => return Request::Refused(WinError::INVALID_PARAMETER),
        Locale::Unmeasured => return Request::Unmeasured(Kernel32Case::CalendarLocaleUnmeasured),
    };
    let Some(calendars) = selected(region, calendar) else {
        return Request::Refused(WinError::INVALID_PARAMETER);
    };
    let code_page = if kind & (USE_CP_ACP | RETURN_NUMBER) != 0 { acp } else { code_page(region) };
    Request::Enumerate(Query { region, calendars, kind: index, code_page })
}

/// 問い合わせ `query` が和暦の元号を読むか。
///
/// # 契約
/// - 後: 日本語の地域で、暦に和暦を含み、種類が CAL_IYEAROFFSETRANGE か CAL_SERASTRING のとき真 @kani(calendar_request_rules)
fn reads_eras(query: &Query) -> bool {
    let japanese_calendar = matches!(query.calendars, [_, JAPANESE_CALENDAR, _] | [JAPANESE_CALENDAR]);
    query.region == Region::Japanese && japanese_calendar && matches!(query.kind, 3 | 4)
}

/// 文字列 `text` をコードページ `code_page` の、終わりの 0 を足したバイトにする。
///
/// # 契約
/// - 拒む: 932 に無い文字、1252 で ASCII でも CJK 統合漢字でもない文字は `None`
/// - 後: 932 は WideCharToMultiByte(932) と同じバイト、1252 は ASCII のままで CJK 統合漢字 (U+4E00..=U+9FFF) は `?` (英語版 Windows で測った和暦の文字列) @kani(calendar_text_ascii)
fn encoded(text: &str, code_page: CodePage) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len().saturating_add(1));
    for c in text.chars() {
        match code_page {
            CodePage::Western => out.push(western_byte(c)?),
            CodePage::Japanese => match cp932::encode(u16::try_from(u32::from(c)).ok()?, false) {
                Encoded::One(byte) => out.push(byte),
                Encoded::Two(lead, trail) => out.extend([lead, trail]),
                Encoded::Default => return None,
            },
        }
    }
    out.push(0);
    Some(out)
}

/// 文字 `c` の 1252 のバイト (表の文字だけ)。
///
/// # 契約
/// - 拒む: ASCII でも CJK 統合漢字でもない文字は `None`
/// - 後: ASCII はそのバイト、CJK 統合漢字は `?` @kani(calendar_text_encoding)
fn western_byte(c: char) -> Option<u8> {
    if c.is_ascii() {
        return u8::try_from(c).ok();
    }
    ('\u{4E00}'..='\u{9FFF}').contains(&c).then_some(b'?')
}

/// 問い合わせ `query` で呼び戻しへ渡すバイト列 (暦の順)。
///
/// # 契約
/// - 拒む: 表に無い暦や変えられない文字は `End`
/// - 後: 暦ごとの表の文字列を `encoded` にして続けた列 @test(sake::guests calinfo::the_default_host_matches_windows)
fn texts_of(query: &Query) -> Result<Vec<Vec<Argument>>, Halt> {
    let mut out = Vec::new();
    for calendar in query.calendars {
        let row = TEXTS.iter().find(|row| row.region == query.region && row.calendar == *calendar).ok_or(Halt::Broken(Broken::State("暦の情報の表の暦")))?;
        let texts = row.texts.get(query.kind.wrapping_sub(1)).ok_or(Halt::Broken(Broken::State("暦の情報の表の種類")))?;
        for text in *texts {
            out.push(vec![Argument::Block(encoded(text, query.code_page).ok_or(Halt::Broken(Broken::State("暦の情報の表の文字")))?)]);
        }
    }
    Ok(out)
}

/// 呼び返しの答えに関わらず TRUE。
const ENDINGS: Endings = Endings { stopped: Answer::new(TRUE), listed: Answer::new(TRUE) };

/// 最後のエラーを変えない呼び返し。
const fn quiet(invoke: Invoke) -> Reporting {
    Reporting { error: None, invoke }
}

/// 最後のエラーを 0 にしてからの呼び返し。
const fn cleared(invoke: Invoke) -> Reporting {
    Reporting { error: Some(WinError::SUCCESS.number()), invoke }
}

/// `EnumCalendarInfoA`。
///
/// # 契約
/// - 拒む: 測っていない旗・地域・誤りの組み合わせは `Refused`
/// - 後: [`request_of`] が断れば 0 とそのエラー。さもなければ (和暦の元号を初めて読むなら最後のエラーを 0 にして) 文字列を一つずつ呼び戻しへ渡し、0 が返るか尽きれば TRUE @test(sake::guests calinfo::the_default_host_matches_windows) @test(sake::guests calera::the_default_host_matches_windows) @test(the_first_eras_clear_the_error_once)
pub struct EnumCalendarInfoA;

impl Operation for EnumCalendarInfoA {
    type Args = (Va, LocaleNumber, Number, Number);
    type State<'a> = &'a mut dyn DateTexts;
    type Ask = Reporting;
    type Next = Callbacks;

    fn start(state: &mut dyn DateTexts, (proc, locale, calendar, kind): Self::Args) -> Result<Step<Reporting, Callbacks>, Halt> {
        let query = match request_of(proc.get(), locale.0, calendar.0, kind.0, state.code_page()) {
            Request::Refused(error) => return Ok(Step::Done(Answer::fail(error, 0))),
            Request::Unmeasured(case) => return Err(Halt::Refused(case.into())),
            Request::Enumerate(query) => query,
        };
        let callbacks = Callbacks::new(proc, texts_of(&query)?);
        let first = reads_eras(&query) && !core::mem::replace(state.eras_read(), true);
        Ok(callbacks.next(if first { cleared } else { quiet }, ENDINGS.listed))
    }

    fn resume(_: &mut dyn DateTexts, next: Callbacks, reply: Returned) -> Result<Step<Reporting, Callbacks>, Halt> {
        Ok(next.returned(&reply, quiet, ENDINGS))
    }
}
