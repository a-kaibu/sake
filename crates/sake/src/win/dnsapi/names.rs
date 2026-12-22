//! dnsapi の名前の比べ方 (`DnsNameCompare_A`・`DnsNameCompare_W`) と確かめ方 (`DnsValidateName_W`)。
//!
//! 全て Windows 実機 (guest/dnsname.golden・guest/dnsmore.golden・guest/dnslike.golden) で測った。
//! - 比べ方は大文字と小文字を区別しない。長さが一つ違うときは、長い方の終わりの `.` を一つだけ除いて比べる (`a` と `a.`、`a.` と `a..` は
//!   同じ)。ASCII でない字は並べ方の重みで比べ、`^` と U+02C6 も同じになる。sake は、写しで同じになる字の組だけを答える。
//! - 確かめ方は、長さ、名札、字の順に見る。長さは UTF-8 のバイトで数え、終わりの `.` を除いて 253 まで、名札は 63 まで。

use crate::end::End;
use crate::guest::Va;
use crate::text::Wtf8;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::DnsapiCase;
use crate::win::ctx::Ctx;
use crate::win::dnsapi::{Dnsapi, needs};
use crate::win::encoding::Encoding;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 名前の関数。
pub static APIS: [Api; 3] = [
    api!(Dnsapi, "DnsNameCompare_A", dns_name_compare_a),
    api!(Dnsapi, "DnsNameCompare_W", dns_name_compare_w),
    api!(Dnsapi, "DnsValidateName_W", dns_validate_name_w),
];

/// 読む名前の長さの上限 (終わりの 0 を含む)。
const LIMIT: usize = 0x1_0000;
/// 名前の長さの上限 (UTF-8 のバイト、終わりの `.` を除く)。
const NAME_MOST: usize = 253;
/// 名札の長さの上限 (UTF-8 のバイト)。
const LABEL_MOST: usize = 63;
/// 名札の区切り。
const DOT: u16 = 0x2E;
/// `*`。
const STAR: u16 = 0x2A;
/// `_`。
const UNDERSCORE: u16 = 0x5F;
/// `-`。
const HYPHEN: u16 = 0x2D;

/// 名前を確かめた答え。強い (後の) ものほど先に答える。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Status {
    /// ERROR_SUCCESS。
    Valid,
    /// DNS_ERROR_NON_RFC_NAME: `_` を含む。
    NonRfc,
    /// DNS_ERROR_INVALID_NAME_CHAR: 使えない字を含む。
    BadUnit,
    /// DNS_ERROR_NUMERIC_NAME: 最後の名札が数字だけ。
    Numeric,
    /// ERROR_INVALID_NAME: 長さか名札の形が違う。
    BadName,
}

impl Status {
    /// Windows のエラーの番号。
    ///
    /// # 契約
    /// - 後: 列挙子の番号 @test(names_match_the_windows_grid)
    ///
    /// 篩型で絞らない: 答えはゲストへ返す語
    #[flux_rs::spec(fn(Self) -> u32)]
    const fn code(self) -> u32 {
        match self {
            Status::Valid => 0,
            Status::NonRfc => 9556,
            Status::BadUnit => 9560,
            Status::Numeric => 9561,
            Status::BadName => 123,
        }
    }
}

/// 一つの単位 `unit` の、名札の字としての答え。
///
/// # 契約
/// - 後: 英数字と `-` と 0x80 以上の字は `Valid`、`_` は `NonRfc`、他は `BadUnit` @kani(dns_unit_rules) @test(names_match_the_windows_grid)
///
/// 篩型で絞らない: 単位は 16 ビットの全ての値をとる
#[flux_rs::spec(fn(u16) -> Status)]
const fn unit_status(unit: u16) -> Status {
    match unit {
        0x30..=0x39 | 0x41..=0x5A | 0x61..=0x7A | HYPHEN | 0x80.. => Status::Valid,
        UNDERSCORE => Status::NonRfc,
        _ => Status::BadUnit,
    }
}

/// 名札 `label` の字の答え。
///
/// # 契約
/// - 後: 最も強い [`unit_status`]。空なら `Valid` @test(names_match_the_windows_grid)
///
/// 篩型で絞らない: 単位はどの値でも (種類に分けるだけ)
#[flux_rs::spec(fn(&[u16]) -> Status)]
fn label_status(label: &[u16]) -> Status {
    let mut worst = Status::Valid;
    for unit in label {
        worst = worst.max(unit_status(*unit));
    }
    worst
}

/// 名札か名前 `units` の UTF-8 のバイト数。
///
/// # 契約
/// - 後: 組にならないサロゲートを 3 バイトと数えた長さ @test(names_match_the_windows_grid)
///
/// 篩型で絞らない: 単位はどの値でも (数えるだけ)
#[flux_rs::spec(fn(&[u16]) -> usize)]
fn utf8_len(units: &[u16]) -> usize {
    Wtf8::from_units(units).as_bytes().len()
}

/// 終わりの `.` を一つ除いた名前。
///
/// # 契約
/// - 後: `.` で終わればその前、他はそのまま @kani(dns_compare_rules)
///
/// 篩型で絞らない: 単位はどの値でも (最後を見るだけ)
#[flux_rs::spec(fn(&[u16]) -> &[u16])]
fn without_dot(name: &[u16]) -> &[u16] {
    name.strip_suffix(&[DOT]).unwrap_or(name)
}

/// 書式 `format` (DNS_NAME_FORMAT) で確かめた名前 `name` の答え。
///
/// # 契約
/// - 拒む: 0 から 6 の他の書式は `UnknownFormat`
/// - 後: 名前 (0・2) は全ての字、名札 (1・3) は `.` の無い名前、ワイルドカード (4) は最初の名札が `*` の名前、SRV (5) は `_` で始まり、名札ごとに先頭の `_` を一つ許す名前、最上位の名札 (6) は最後の名札が数字だけでない名前 @test(names_match_the_windows_grid)
///
/// 篩型で絞らない: 単位と書式はどの値でも (種類に分けるだけ)
#[flux_rs::spec(fn(&[u16], u32) -> Result<Status, DnsapiCase>)]
fn validated(name: &[u16], format: u32) -> Result<Status, DnsapiCase> {
    let inner = without_dot(name);
    let first = name.first().copied();
    let label_only = match format {
        1 | 3 => true,
        0 | 2 | 4 | 5 => false,
        6 => return Ok(top_status(inner)),
        _ => return Err(DnsapiCase::UnknownFormat),
    };
    if !well_formed(name, inner) || (label_only && name.contains(&DOT)) || (format == 4 && first != Some(STAR)) || (format == 5 && first != Some(UNDERSCORE)) {
        return Ok(Status::BadName);
    }
    let mut worst = Status::Valid;
    let mut leading = format == 4;
    for label in inner.split(|unit| *unit == DOT) {
        let checked = if format == 5 { service_label(label) } else { label };
        if !(leading && label == [STAR]) {
            worst = worst.max(label_status(checked));
        }
        leading = false;
    }
    Ok(worst)
}

/// SRV の名札の、字を確かめる部分。
///
/// # 契約
/// - 後: 後に字の続く先頭の `_` を一つ除いたもの @test(names_match_the_windows_grid)
///
/// 篩型で絞らない: 単位はどの値でも (先頭を見るだけ)
#[flux_rs::spec(fn(&[u16]) -> &[u16])]
fn service_label(label: &[u16]) -> &[u16] {
    match label.strip_prefix(&[UNDERSCORE]) {
        Some(rest) if !rest.is_empty() => rest,
        Some(_) | None => label,
    }
}

/// 長さと名札の形が正しいか。`inner` は終わりの `.` を除いた `name`。
///
/// # 契約
/// - 後: 空でなく、253 バイトまでで、名札が全て 1 から 63 バイトなら真。`.` だけの名前 (根) も真 @test(names_match_the_windows_grid)
///
/// 篩型で絞らない: 単位はどの値でも (数えるだけ)
#[flux_rs::spec(fn(&[u16], &[u16]) -> bool)]
fn well_formed(name: &[u16], inner: &[u16]) -> bool {
    if name == [DOT] {
        return true;
    }
    if utf8_len(inner) > NAME_MOST {
        return false;
    }
    for label in inner.split(|unit| *unit == DOT) {
        if label.is_empty() || utf8_len(label) > LABEL_MOST {
            return false;
        }
    }
    true
}

/// 最上位の名札の書式の答え。`inner` は終わりの `.` を除いた名前。
///
/// # 契約
/// - 後: `.` の後の最後の名札が一つ以上の数字だけなら `Numeric`、他は `Valid` (形は確かめない) @test(names_match_the_windows_grid)
///
/// 篩型で絞らない: 単位はどの値でも (種類に分けるだけ)
#[flux_rs::spec(fn(&[u16]) -> Status)]
fn top_status(inner: &[u16]) -> Status {
    let mut digits = 0usize;
    for unit in inner.iter().rev() {
        match *unit {
            0x30..=0x39 => digits = digits.saturating_add(1),
            DOT if digits != 0 => return Status::Numeric,
            _ => return Status::Valid,
        }
    }
    Status::Valid
}

/// 名前 `left` と `right` が同じか。
///
/// # 契約
/// - 拒む: 写しで同じにならず、ASCII でない字を持つ名前は `None` (並べ方の重みで比べる)
/// - 後: 大文字の写しが同じなら真。長さが一つ違えば、長い方の終わりの `.` を除いて比べる @kani(dns_compare_rules) @test(sake::guests dnsname::the_default_host_matches_windows)
///
/// 篩型で絞らない: 単位はどの値でも (表を引いて比べるだけ)
#[flux_rs::spec(fn(&[u16], &[u16]) -> Option<bool>)]
fn same_name(left: &[u16], right: &[u16]) -> Option<bool> {
    let (long, short) = if left.len() > right.len() { (left, right) } else { (right, left) };
    let long = if long.len().checked_sub(short.len()) == Some(1) { without_dot(long) } else { long };
    let mut same = long.len() == short.len();
    let mut plain = true;
    for (one, other) in long.iter().zip(short) {
        same &= needs::upper(*one) == needs::upper(*other);
    }
    for unit in long.iter().chain(short) {
        plain &= *unit < 0x80;
    }
    if same || plain { Some(same) } else { None }
}

/// 番地 `at` の A か W の名前の単位。A のバイトはそのまま一つの単位にする。
///
/// # 契約
/// - 拒む: 長すぎる名前は `api` の `Unsupported`、読めなければ access violation の答え、kome の失敗なら `End`
/// - 後: 終わりの 0 の前まで @test(sake::guests dnsname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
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
        same_name(&left, &right)
    };
    same.map(|same| Reply::Return(u32::from(same))).ok_or(unsupported(api, DnsapiCase::NonAsciiName))
}

/// `DnsNameCompare_A(名前, 名前)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`compare`] @test(sake::guests dnsname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dnsapi>, (u32, u32)) -> Result<Reply, End>)]
fn dns_name_compare_a(ctx: &mut Ctx<'_, '_, Dnsapi>, (left, right): (u32, u32)) -> Result<Reply, End> {
    compare(ctx, "DnsNameCompare_A", left, right, Encoding::Ansi)
}

/// `DnsNameCompare_W(名前, 名前)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`compare`] @test(sake::guests dnsname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dnsapi>, (u32, u32)) -> Result<Reply, End>)]
fn dns_name_compare_w(ctx: &mut Ctx<'_, '_, Dnsapi>, (left, right): (u32, u32)) -> Result<Reply, End> {
    compare(ctx, "DnsNameCompare_W", left, right, Encoding::Wide)
}

/// `DnsValidateName_W(名前, 書式)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`validated`] の番号。最後のエラーは変えない @test(sake::guests dnsmore::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dnsapi>, (u32, u32)) -> Result<Reply, End>)]
fn dns_validate_name_w(ctx: &mut Ctx<'_, '_, Dnsapi>, (name, format): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "DnsValidateName_W";
    let name = match name_at(ctx, API, name, Encoding::Wide)? {
        Ok(name) => name,
        Err(raised) => return Ok(raised),
    };
    validated(&name, format).map(|status| Reply::Return(status.code())).map_err(|case| unsupported(API, case))
}
