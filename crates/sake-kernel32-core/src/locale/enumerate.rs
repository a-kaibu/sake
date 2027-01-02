//! 地域の列挙 (kernel32 の `EnumSystemLocalesA`・`EnumSystemLocalesEx`)。
//!
//! EnumSystemLocalesEx (guest/localesex.golden): LOCALE_WINDOWS | LOCALE_SUPPLEMENTAL で、実機の 913 の地域を表の順に
//! (名前, 旗, lParam) で呼び戻す。国の無い地域の旗は 0x11、国のある地域と不変の地域 (空の名前) は 0x21。呼び戻しが
//! FALSE なら止めて TRUE。LOCALE_ALTERNATE_SORTS は並べ方だけが違う地域を表の順に呼び戻す (guest/localealt.golden)。NULL の呼び戻しは 0 と ERROR_INVALID_PARAMETER。最後のエラーは変えない。

use sake_winapi::args::{Flags, Param, Reserved};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::invoke::{Argument, Invoke};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use super::calls::info::{Listing, listing};
use super::calls::named::kind_flags;
use super::installed::{ALTERNATE_SORTS, INSTALLED};
use super::names::{ALTERNATES, NAMED};
use crate::callbacks::{Callbacks, Endings, List};
use crate::cases::Kernel32Case;

#[cfg(test)]
mod tests;

/// 測った EnumSystemLocalesEx の旗 (LOCALE_WINDOWS | LOCALE_SUPPLEMENTAL)。
const WINDOWS_AND_SUPPLEMENTAL: u32 = 0x3;
/// 測った EnumSystemLocalesEx の旗 (LOCALE_ALTERNATE_SORTS)。
const ALTERNATE: u32 = 0x4;
/// 呼び返しの答えに関わらず TRUE。
const ENDINGS: Endings = Endings { stopped: Answer::new(TRUE), listed: Answer::new(TRUE) };

/// 扱わない使い方で止める。
fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// `EnumSystemLocalesA(呼び戻し, 旗)`。
///
/// # 契約
/// - 拒む: 呼び戻しが NULL か測っていない旗は `Refused`
/// - 後: [`listing`] が断れば FALSE と ERROR_INVALID_FLAGS。さもなければ地域の番号を 8 桁の小文字の 16 進の文字列にして表の順に一つずつ呼び戻しへ渡し、0 が返るか尽きれば TRUE。最後のエラーは変えない @test(sake::guests locales::the_default_host_matches_windows) @test(every_locale_is_spelled_in_eight_digits)
pub struct EnumSystemLocalesA;

impl List for EnumSystemLocalesA {
    type Args = (Va, Flags);
    type State<'a> = ();
    type Ask = Invoke;
    const ENDINGS: Endings = ENDINGS;

    fn list((): (), (proc, flags): Self::Args) -> Result<Result<Callbacks, Answer>, Halt> {
        if proc.get() == 0 {
            return Err(refused(Kernel32Case::NullLocaleCallback));
        }
        let lcids = match lcids(flags.0)? {
            Ok(lcids) => lcids,
            Err(answer) => return Ok(Err(answer)),
        };
        let calls = lcids.iter().map(|lcid| vec![Argument::Block(format!("{lcid:08x}\0").into_bytes())]).collect();
        Ok(Ok(Callbacks::new(proc, calls)))
    }
}

/// `EnumSystemLocalesA`・`W` の旗の選ぶ地域の番号か、呼び戻さない答え。
fn lcids(flags: u32) -> Result<Result<Vec<u32>, Answer>, Halt> {
    match listing(flags) {
        Listing::Installed => Ok(Ok(INSTALLED.iter().map(|entry| entry.lcid).collect())),
        Listing::AlternateSorts => Ok(Ok(ALTERNATE_SORTS.to_vec())),
        Listing::Refused => Ok(Err(Answer::fail(WinError::INVALID_FLAGS, FALSE))),
        Listing::Unmeasured => Err(refused(Kernel32Case::UnmeasuredLocaleFlags)),
    }
}

/// `EnumSystemLocalesW` で ERROR_INVALID_FLAGS と測った旗。
const BAD_WIDE_FLAGS: u32 = 0x100;

/// `EnumSystemLocalesW(呼び戻し, 旗)`。
///
/// # 契約
/// - 拒む: 測っていない旗は `Refused`
/// - 後: [`EnumSystemLocalesA`] と同じ地域の番号の文字列を UTF-16 で呼び戻す。NULL の呼び戻しは 0 と ERROR_INVALID_PARAMETER @test(sake::guests locex::the_default_host_matches_windows) @test(every_locale_is_spelled_in_eight_digits)
pub struct EnumSystemLocalesW;

impl List for EnumSystemLocalesW {
    type Args = (Va, Flags);
    type State<'a> = ();
    type Ask = Invoke;
    const ENDINGS: Endings = ENDINGS;

    fn list((): (), (proc, flags): Self::Args) -> Result<Result<Callbacks, Answer>, Halt> {
        if flags.0 == BAD_WIDE_FLAGS {
            return Ok(Err(Answer::fail(WinError::INVALID_FLAGS, FALSE)));
        }
        if proc.get() == 0 {
            return Ok(Err(Answer::fail(WinError::INVALID_PARAMETER, FALSE)));
        }
        let lcids = match lcids(flags.0)? {
            Ok(lcids) => lcids,
            Err(answer) => return Ok(Err(answer)),
        };
        let calls = lcids.iter().map(|lcid| vec![Argument::Block(wide_bytes(&format!("{lcid:08x}")))]).collect();
        Ok(Ok(Callbacks::new(proc, calls)))
    }
}

/// UTF-16 にして終わりの 0 を足したバイト。
fn wide_bytes(text: &str) -> Vec<u8> {
    text.encode_utf16().chain(core::iter::once(0)).flat_map(u16::to_le_bytes).collect()
}

/// `EnumSystemLocalesEx(呼び戻し, 旗, lParam, 予約)`。
///
/// # 契約
/// - 拒む: LOCALE_WINDOWS | LOCALE_SUPPLEMENTAL か LOCALE_ALTERNATE_SORTS でない旗と NULL でない予約は `Refused`
/// - 後: 表の地域 (LOCALE_ALTERNATE_SORTS なら並べ方だけが違う地域) を順に (名前, 旗, lParam) で呼び戻し、FALSE が返るか尽きれば TRUE。NULL の呼び戻しは 0 と ERROR_INVALID_PARAMETER。最後のエラーは変えない (guest/localesex.golden の all・stop・null) @test(sake::guests localesex::the_default_host_matches_windows) @test(sake::guests localealt::the_default_host_matches_windows) @test(every_call_carries_the_parameter)
pub struct EnumSystemLocalesEx;

impl List for EnumSystemLocalesEx {
    type Args = (Va, Flags, Param, Reserved);
    type State<'a> = ();
    type Ask = Invoke;
    const ENDINGS: Endings = ENDINGS;

    fn list((): (), (proc, flags, param, reserved): Self::Args) -> Result<Result<Callbacks, Answer>, Halt> {
        if flags.0 != WINDOWS_AND_SUPPLEMENTAL && flags.0 != ALTERNATE {
            return Err(refused(Kernel32Case::UnmeasuredLocaleFlags));
        }
        if reserved.0 != 0 {
            return Err(refused(Kernel32Case::ReservedLocaleArgument));
        }
        if proc.get() == 0 {
            return Ok(Err(Answer::fail(WinError::INVALID_PARAMETER, FALSE)));
        }
        let call = |name: &str, given: u32| vec![Argument::Block(wide_bytes(name)), Argument::Value(given), Argument::Value(param.0)];
        let calls = if flags.0 == ALTERNATE {
            ALTERNATES.iter().map(|&(name, given)| call(name, given)).collect()
        } else {
            NAMED.iter().map(|named| call(named.name, kind_flags(named.kind))).collect()
        };
        Ok(Ok(Callbacks::new(proc, calls)))
    }
}
