//! dnsapi の名前の比べ方 (`DnsNameCompare_A`・`DnsNameCompare_W`) と確かめ方 (`DnsValidateName`)。
//!
//! 全て Windows 実機 (guest/dnsname.golden・guest/dnsmore.golden・guest/dnslike.golden・guest/dnsrecords.golden) で測った。
//! - 比べ方と確かめ方は `sake-net-core` の names。大文字の写しは ole32 と同じ表を渡す。

use sake::end::End;
use sake::guest::Va;
use sake_net_core::names::{same_name, validated, validated_narrow};
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake::win::args::ValueType;
use sake::win::error::WinError;
use sake_kernel32_core::codepage;
use sake_net_core::dns::INVALID_PARAMETER;
use crate::dnsapi::cases::DnsapiCase;
use sake::win::ctx::Ctx;
use crate::dnsapi::{Dnsapi, needs};
use sake::win::encoding::Encoding;


/// 名前の関数。
pub static APIS: [Api; 5] = [
    api!(Dnsapi, "DnsNameCompare_A", dns_name_compare_a),
    api!(Dnsapi, "DnsNameCompare_W", dns_name_compare_w),
    api!(Dnsapi, "DnsValidateName_A", dns_validate_name_a),
    api!(Dnsapi, "DnsValidateName_UTF8", dns_validate_name_utf8),
    api!(Dnsapi, "DnsValidateName_W", dns_validate_name_w),
];

/// 読む名前の長さの上限 (終わりの 0 を含む)。
const LIMIT: usize = 0x1_0000;
/// 番地 `at` の A か W の名前の単位。A のバイトはそのまま一つの単位にする。
///
/// # 契約
/// - 拒む: 長すぎる名前は `api` の `Unsupported`、読めなければ access violation の答え、kome の失敗なら `End`
/// - 後: 終わりの 0 の前まで @test(sake::guests dnsname::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
#[flux_rs::spec(fn(&mut Ctx<Dnsapi>, &str, u32, Encoding) -> Result<Result<Vec<u16>, Reply>, End>)]
fn name_at(ctx: &mut Ctx<'_, '_, Dnsapi>, api: &'static str, at: u32, encoding: Encoding) -> Result<Result<Vec<u16>, Reply>, End> {
    let call = ctx.at();
    let units = if encoding == Encoding::Wide {
        match abi::read_wide(ctx.process(), ctx.env(), Va::new(at), LIMIT).or_raise(call)? {
            Ok(text) => text.map(|text| text.units().to_vec()),
            Err(raised) => return Ok(Err(raised)),
        }
    } else {
        match abi::read_c_string(ctx.process(), ctx.env(), Va::new(at), LIMIT).or_raise(call)? {
            Ok(text) => text.map(|text| text.into_iter().map(u16::from).collect()),
            Err(raised) => return Ok(Err(raised)),
        }
    };
    Ok(Ok(units.ok_or(unsupported(api, DnsapiCase::LongName))?))
}

/// DnsNameCompare の A と W。
///
/// # 契約
/// - 拒む: 長すぎる名前と、ASCII でない字の違う名前は `api` の `Unsupported`、読めなければ access violation の答え、kome の失敗なら `End`
/// - 後: 両方が NULL なら 1、片方だけなら 0、他は [`same_name`] (A の 0x80 以上のバイトは、同じ並びのときだけ答える) @test(sake::guests dnsname::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
#[flux_rs::spec(fn(&mut Ctx<Dnsapi>, &str, u32, u32, Encoding) -> Result<Reply, End>)]
fn compare(ctx: &mut Ctx<'_, '_, Dnsapi>, api: &'static str, left: u32, right: u32, encoding: Encoding) -> Result<Reply, End> {
    if left == 0 || right == 0 {
        return Ok(Reply::Return(u32::from(left == right)));
    }
    let left = match name_at(ctx, api, left, encoding)? {
        Ok(name) => name,
        Err(raised) => return Ok(raised),
    };
    let right = match name_at(ctx, api, right, encoding)? {
        Ok(name) => name,
        Err(raised) => return Ok(raised),
    };
    let bytes = encoding == Encoding::Ansi && left.iter().chain(&right).any(|unit| *unit >= 0x80);
    let same = if left == right {
        Some(true)
    } else if bytes {
        None
    } else {
        same_name(&left, &right, needs::upper)
    };
    same.map(|same| Reply::Return(u32::from(same))).ok_or(unsupported(api, DnsapiCase::NonAsciiName))
}

/// `DnsNameCompare_A(名前, 名前)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`compare`] @test(sake::guests dnsname::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
#[flux_rs::spec(fn(&mut Ctx<Dnsapi>, (Va, Va)) -> Result<Reply, End>)]
fn dns_name_compare_a(ctx: &mut Ctx<'_, '_, Dnsapi>, (left, right): (Va, Va)) -> Result<Reply, End> {
    compare(ctx, "DnsNameCompare_A", left.get(), right.get(), Encoding::Ansi)
}

/// `DnsNameCompare_W(名前, 名前)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`compare`] @test(sake::guests dnsname::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
#[flux_rs::spec(fn(&mut Ctx<Dnsapi>, (Va, Va)) -> Result<Reply, End>)]
fn dns_name_compare_w(ctx: &mut Ctx<'_, '_, Dnsapi>, (left, right): (Va, Va)) -> Result<Reply, End> {
    compare(ctx, "DnsNameCompare_W", left.get(), right.get(), Encoding::Wide)
}

/// `DnsValidateName_W(名前, 書式)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`validated`] の番号。最後のエラーは変えない @test(sake::guests dnsmore::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
#[flux_rs::spec(fn(&mut Ctx<Dnsapi>, (Va, ValueType)) -> Result<Reply, End>)]
fn dns_validate_name_w(ctx: &mut Ctx<'_, '_, Dnsapi>, (name, format): (Va, ValueType)) -> Result<Reply, End> {
    const API: &str = "DnsValidateName_W";
    let name = match name_at(ctx, API, name.get(), Encoding::Wide)? {
        Ok(name) => name,
        Err(raised) => return Ok(raised),
    };
    validated(&name, format.0).map(|status| Reply::Return(status.code())).ok_or(unsupported(API, DnsapiCase::UnknownFormat))
}

/// ERROR_INVALID_NAME。
const INVALID_NAME: u32 = 123;
/// DNS_NAME_FORMAT の最上位の名札。
const TOP_LABEL: u32 = 6;

/// 直した名前 (`None` は直せない) の [`validated_narrow`] の番号。
///
/// # 契約
/// - 拒む: 0 から 6 の他の書式は `Unsupported`
/// - 後: 直せなければ 123、他は [`validated_narrow`] の番号 @test(sake::guests dnsrecords::the_default_host_matches_windows)
fn validated_text(api: &'static str, name: Option<Vec<u16>>, format: u32) -> Result<u32, End> {
    let Some(name) = name else { return Ok(INVALID_NAME) };
    let status = validated_narrow(&name, format).ok_or(unsupported(api, DnsapiCase::UnknownFormat))?;
    Ok(status.code())
}

/// 空の名前の答え。
///
/// # 契約
/// - 後: 書式 6 は 0 で最後のエラー 87、他は 123 @test(sake::guests dnsrecords::the_default_host_matches_windows)
fn empty_name(ctx: &mut Ctx<'_, '_, Dnsapi>, format: u32) -> Result<u32, End> {
    if format == TOP_LABEL {
        ctx.set_last_error(WinError::INVALID_PARAMETER)?;
        return Ok(0);
    }
    Ok(INVALID_NAME)
}

/// `DnsValidateName_A` と `_UTF8` が読む名前のバイト。
fn narrow_name(ctx: &mut Ctx<'_, '_, Dnsapi>, api: &'static str, name: Va) -> Result<Option<Vec<u8>>, End> {
    if name.get() == 0 {
        return Ok(None);
    }
    let read = abi::read_c_string(ctx.process(), ctx.env(), name, LIMIT).or_unsupported(api, DnsapiCase::UnknownBlock)?;
    Ok(Some(read.ok_or(unsupported(api, DnsapiCase::LongName))?))
}

/// `DnsValidateName_A(名前, 書式)`。
///
/// # 契約
/// - 拒む: [`validated_text`] と同じ、読めない名前は `Unsupported`
/// - 後: ANSI のコードページで直した名前の番号。NULL は 123、7 以上の書式は 87 @test(sake::guests dnsrecords::the_default_host_matches_windows)
fn dns_validate_name_a(ctx: &mut Ctx<'_, '_, Dnsapi>, (name, format): (Va, ValueType)) -> Result<Reply, End> {
    const API: &str = "DnsValidateName_A";
    let Some(bytes) = narrow_name(ctx, API, name)? else { return Ok(Reply::Return(INVALID_NAME)) };
    if bytes.is_empty() {
        return Ok(Reply::Return(empty_name(ctx, format.0)?));
    }
    if format.0 > TOP_LABEL {
        return Ok(Reply::Return(INVALID_PARAMETER));
    }
    let name = codepage::wide(&bytes, ctx.core().code_page);
    Ok(Reply::Return(validated_text(API, name, format.0)?))
}

/// `DnsValidateName_UTF8(名前, 書式)`。
///
/// # 契約
/// - 拒む: [`validated_text`] と同じ、読めない名前は `Unsupported`
/// - 後: UTF-8 でなければ 123 (書式 6 は最後のエラー 1113)、7 以上の書式は 87。書式 6 の空の名前は 0 で最後のエラー 87 @test(sake::guests dnsrecords::the_default_host_matches_windows)
fn dns_validate_name_utf8(ctx: &mut Ctx<'_, '_, Dnsapi>, (name, format): (Va, ValueType)) -> Result<Reply, End> {
    const API: &str = "DnsValidateName_UTF8";
    let Some(bytes) = narrow_name(ctx, API, name)? else { return Ok(Reply::Return(INVALID_NAME)) };
    let Ok(text) = str::from_utf8(&bytes) else {
        if format.0 == TOP_LABEL {
            ctx.set_last_error(WinError::code::<1113>())?;
        }
        return Ok(Reply::Return(INVALID_NAME));
    };
    if text.is_empty() {
        return Ok(Reply::Return(empty_name(ctx, format.0)?));
    }
    if format.0 > TOP_LABEL {
        return Ok(Reply::Return(INVALID_PARAMETER));
    }
    let units: Vec<u16> = text.encode_utf16().collect();
    Ok(Reply::Return(validated_text(API, Some(units), format.0)?))
}
