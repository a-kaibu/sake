//! 名前の比べ方 (`DnsNameCompare_A`・`DnsNameCompare_W`) と確かめ方 (`DnsValidateName`)。
//!
//! 全て Windows 実機 (guest/dnsname.golden・guest/dnsmore.golden・guest/dnslike.golden・guest/dnsrecords.golden) で測った。
//! - 比べ方と確かめ方は `sake-net-core` の names。大文字の写しは ole32 と同じ表を渡す。

use sake_winapi::step::refuse_fault;
use sake_kernel32_core::{codepage, ctype};
use sake_net_core::dns::INVALID_PARAMETER;
use sake_net_core::names::{same_name, validated, validated_narrow};
use sake_winapi::args::ValueType;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::memory::{LIMIT, };
use crate::{Dns, DnsapiCase, case};

/// ERROR_INVALID_NAME。
const INVALID_NAME: u32 = 123;
/// DNS_NAME_FORMAT の最上位の名札。
const TOP_LABEL: u32 = 6;

/// A か W の名前。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Encoding {
    Ansi,
    Wide,
}

/// 番地 `at` の名前の単位。A のバイトはそのまま一つの単位にする。読めなければ access violation。
fn name_at(state: &mut Dns<'_>, at: Va, encoding: Encoding) -> Result<Vec<u16>, Halt> {
    let units = if encoding == Encoding::Wide {
        state.guest.wide_string(at, LIMIT)?
    } else {
        state.guest.c_string(at, LIMIT)?.map(|text| text.into_iter().map(u16::from).collect())
    };
    units.ok_or(case(DnsapiCase::LongName))
}

/// 両方が NULL なら 1、片方だけなら 0、他は [`same_name`] (A の 0x80 以上のバイトは、同じ並びのときだけ答える)。
fn compare(mut state: Dns<'_>, (left, right): (Va, Va), encoding: Encoding) -> Result<Answer, Halt> {
    if left.get() == 0 || right.get() == 0 {
        return Ok(Answer::new(u32::from(left.get() == right.get())));
    }
    let left = name_at(&mut state, left, encoding)?;
    let right = name_at(&mut state, right, encoding)?;
    let bytes = encoding == Encoding::Ansi && left.iter().chain(&right).any(|unit| *unit >= 0x80);
    let same = if left == right {
        Some(true)
    } else if bytes {
        None
    } else {
        same_name(&left, &right, ctype::upper)
    };
    same.map(|same| Answer::new(u32::from(same))).ok_or(case(DnsapiCase::NonAsciiName))
}

/// `DnsNameCompare_A(名前, 名前)`。
///
/// # Errors
///
/// 触れられない番地と、測っていない使い方。
pub fn compare_a(state: Dns<'_>, names: (Va, Va)) -> Result<Answer, Halt> {
    compare(state, names, Encoding::Ansi)
}

/// `DnsNameCompare_W(名前, 名前)`。
///
/// # Errors
///
/// 触れられない番地と、測っていない使い方。
pub fn compare_w(state: Dns<'_>, names: (Va, Va)) -> Result<Answer, Halt> {
    compare(state, names, Encoding::Wide)
}

/// `DnsValidateName_W(名前, 書式)`。[`validated`] の番号で、最後のエラーは変えない。
///
/// # Errors
///
/// 触れられない番地と、測っていない使い方。
pub fn validate_w(mut state: Dns<'_>, (name, format): (Va, ValueType)) -> Result<Answer, Halt> {
    let name = name_at(&mut state, name, Encoding::Wide)?;
    validated(&name, format.0).map(|status| Answer::new(status.code())).ok_or(case(DnsapiCase::UnknownFormat))
}

/// 直した名前 (`None` は直せない) の [`validated_narrow`] の番号。直せなければ 123。
fn validated_text(name: Option<Vec<u16>>, format: u32) -> Result<Answer, Halt> {
    let Some(name) = name else { return Ok(Answer::new(INVALID_NAME)) };
    let status = validated_narrow(&name, format).ok_or(case(DnsapiCase::UnknownFormat))?;
    Ok(Answer::new(status.code()))
}

/// 空の名前の答え。書式 6 は 0 で最後のエラー 87、他は 123。
const fn empty_name(format: u32) -> Answer {
    if format == TOP_LABEL { Answer::fail(WinError::INVALID_PARAMETER, 0) } else { Answer::new(INVALID_NAME) }
}

/// `_A` と `_UTF8` が読む名前のバイト。
fn narrow_name(state: &mut Dns<'_>, name: Va) -> Result<Option<Vec<u8>>, Halt> {
    if name.get() == 0 {
        return Ok(None);
    }
    let read = refuse_fault(state.guest.c_string(name, LIMIT), DnsapiCase::UnknownBlock)?;
    Ok(Some(read.ok_or(case(DnsapiCase::LongName))?))
}

/// `DnsValidateName_A(名前, 書式)`。ANSI のコードページで直した名前の番号。NULL は 123、7 以上の書式は 87。
///
/// # Errors
///
/// 読めない名前と、測っていない使い方。
pub fn validate_a(mut state: Dns<'_>, (name, format): (Va, ValueType)) -> Result<Answer, Halt> {
    let Some(bytes) = narrow_name(&mut state, name)? else { return Ok(Answer::new(INVALID_NAME)) };
    if bytes.is_empty() {
        return Ok(empty_name(format.0));
    }
    if format.0 > TOP_LABEL {
        return Ok(Answer::new(INVALID_PARAMETER));
    }
    validated_text(codepage::wide(&bytes, state.code_page), format.0)
}

/// `DnsValidateName_UTF8(名前, 書式)`。UTF-8 でなければ 123 (書式 6 は最後のエラー 1113)、7 以上の書式は 87。
///
/// # Errors
///
/// 読めない名前と、測っていない使い方。
pub fn validate_utf8(mut state: Dns<'_>, (name, format): (Va, ValueType)) -> Result<Answer, Halt> {
    let Some(bytes) = narrow_name(&mut state, name)? else { return Ok(Answer::new(INVALID_NAME)) };
    let Ok(text) = str::from_utf8(&bytes) else {
        return Ok(if format.0 == TOP_LABEL { Answer::fail(WinError::code::<1113>(), INVALID_NAME) } else { Answer::new(INVALID_NAME) });
    };
    if text.is_empty() {
        return Ok(empty_name(format.0));
    }
    if format.0 > TOP_LABEL {
        return Ok(Answer::new(INVALID_PARAMETER));
    }
    validated_text(Some(text.encode_utf16().collect()), format.0)
}
