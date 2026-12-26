//! 証明書の CERT_CONTEXT と CERT_INFO の並び、指紋、探し方。
//!
//! Windows 実機の値は guest/sigcert.golden。

use sha1::{Digest as _, Sha1};

use crate::der::{OCTET_STRING, Reader, Value};
use crate::layout::{Layout, Null, words};
use crate::signed::{Certificate, SignedData, certificate};

#[cfg(test)]
mod tests;

/// CERT_CONTEXT の大きさ。
const CONTEXT: usize = 20;
/// CERT_INFO を置く位置 (8 バイトの境)。
const INFO_AT: usize = 24;
/// CERT_INFO の大きさ。
const INFO: usize = 112;
/// X509_ASN_ENCODING。
const X509_ENCODING: u32 = 1;
/// 1601 年から 1970 年までの秒。
const EPOCH_GAP: i64 = 11_644_473_600;

/// CERT_SHA1_HASH_PROP_ID。
const SHA1_HASH: u32 = 3;
/// CERT_MD5_HASH_PROP_ID。
const MD5_HASH: u32 = 4;
/// CERT_KEY_IDENTIFIER_PROP_ID。
const KEY_IDENTIFIER: u32 = 20;
/// subjectKeyIdentifier。
const SUBJECT_KEY_IDENTIFIER: &str = "2.5.29.14";
/// CERT_FRIENDLY_NAME_PROP_ID。
const FRIENDLY_NAME: u32 = 11;
/// CERT_SHA256_HASH_PROP_ID。
const SHA256_HASH: u32 = 107;

/// 1970 年 1 月 1 日からの日数 (グレゴリオ暦)。
fn days(year: i64, month: i64, day: i64) -> Option<i64> {
    let year = if month <= 2 { year.checked_sub(1)? } else { year };
    let era = year.checked_div_euclid(400)?;
    let of_era = year.checked_rem_euclid(400)?;
    let shifted = month.checked_add(9)?.checked_rem(12)?;
    let of_year = shifted.checked_mul(153)?.checked_add(2)?.checked_div(5)?.checked_add(day)?.checked_sub(1)?;
    let leaps = (of_era / 4).checked_sub(of_era / 100)?;
    let of_cycle = of_era.checked_mul(365)?.checked_add(leaps)?.checked_add(of_year)?;
    era.checked_mul(146_097)?.checked_add(of_cycle)?.checked_sub(719_468)
}

/// UTCTime か GeneralizedTime (秒まであって `Z` で終わるもの) の FILETIME。
#[must_use]
pub fn file_time(time: Value<'_>) -> Option<u64> {
    let digits = time.body.strip_suffix(b"Z")?;
    let number = |range: std::ops::Range<usize>| {
        digits.get(range)?.iter().try_fold(0_i64, |sum, &c| sum.checked_mul(10)?.checked_add(i64::from(c.checked_sub(b'0').filter(|&d| d < 10)?)))
    };
    let (year, rest): (i64, usize) = match (time.tag, digits.len()) {
        (0x17, 12) => {
            let short = number(0..2)?;
            (short.checked_add(if short < 50 { 2000 } else { 1900 })?, 2)
        }
        (0x18, 14) => (number(0..4)?, 4),
        _ => return None,
    };
    let part = |at: usize| {
        let from = rest.checked_add(at)?;
        number(from..from.checked_add(2)?)
    };
    let seconds = days(year, part(0)?, part(2)?)?
        .checked_mul(86_400)?
        .checked_add(part(4)?.checked_mul(3600)?)?
        .checked_add(part(6)?.checked_mul(60)?)?
        .checked_add(part(8)?)?;
    u64::try_from(seconds.checked_add(EPOCH_GAP)?).ok()?.checked_mul(10_000_000)
}

/// `certificate` の CERT_CONTEXT と、その指すもの。`base` は入れ物の番地、`store` は証明書の入れ物のハンドル。
#[must_use]
pub fn context(certificate: &Certificate<'_>, Place { base, store }: Place) -> Option<Vec<u8>> {
    let mut layout = Layout::new(base, INFO_AT + INFO);
    let encoded = layout.blob(certificate.encoded)?;
    let serial: Vec<u8> = certificate.serial.iter().rev().copied().collect();
    let serial = layout.blob(&serial)?;
    let signature = layout.algorithm(&certificate.signature_algorithm, Null::Kept)?;
    let issuer = layout.blob(certificate.issuer)?;
    let not_before = file_time(certificate.not_before)?.to_le_bytes();
    let not_after = file_time(certificate.not_after)?.to_le_bytes();
    let subject = layout.blob(certificate.subject)?;
    let key_algorithm = layout.algorithm(&certificate.key_algorithm, Null::Kept)?;
    let [key_size, key_at] = layout.blob(certificate.key.bytes)?;
    let mut items = Vec::new();
    for extension in &certificate.extensions {
        let oid = layout.oid(&extension.oid)?;
        let [size, at] = layout.blob(extension.value)?;
        items.push([oid, u32::from(extension.critical), size, at]);
    }
    let count = u32::try_from(items.len()).ok()?;
    let extensions = layout.place(&words(items.iter().flatten()))?;
    // 版 2 の固有の番号は無い (大きさ・番地・余りのビットが 0)。
    let unique_ids = [0_u32; 6];
    let version = u32::from(certificate.version);
    let mut info = words(std::iter::once(&version).chain(&serial).chain(&signature).chain(&issuer));
    info.extend(not_before);
    info.extend(not_after);
    let key = [key_size, key_at, u32::from(certificate.key.unused)];
    info.extend(words(subject.iter().chain(&key_algorithm).chain(&key).chain(&unique_ids).chain(&[count, extensions])));
    let info_at = base.wrapping_add(u32::try_from(INFO_AT).ok()?);
    let [encoded_size, encoded_at] = encoded;
    let mut head = words([X509_ENCODING, encoded_at, encoded_size, info_at, store].iter());
    head.resize(INFO_AT, 0);
    head.extend(info);
    debug_assert!(head.len() == INFO_AT + INFO && CONTEXT <= INFO_AT);
    layout.finish(&head)
}

/// [`context`] を置く所。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    /// 入れ物の番地。
    pub base: u32,
    /// 証明書の入れ物のハンドル。
    pub store: u32,
}

/// 指紋などの証明書の性質。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Property {
    /// 値。
    Value(Vec<u8>),
    /// この性質は持たない (CRYPT_E_NOT_FOUND)。
    Missing,
    /// 測っていない性質。
    Unread,
}

/// 証明書 (DER の全体) の性質 `id`。
#[must_use]
pub fn property(encoded: &[u8], id: u32) -> Property {
    match id {
        SHA1_HASH => Property::Value(Sha1::digest(encoded).to_vec()),
        MD5_HASH => Property::Value(md5::Md5::digest(encoded).to_vec()),
        SHA256_HASH => Property::Value(sha2::Sha256::digest(encoded).to_vec()),
        FRIENDLY_NAME => Property::Missing,
        KEY_IDENTIFIER => match key_identifier(encoded) {
            Some(identifier) => Property::Value(identifier),
            // 拡張の無い証明書の鍵の番号の作り方は測っていない。
            None => Property::Unread,
        },
        _ => Property::Unread,
    }
}

/// 拡張の持つ持ち主の鍵の番号。
fn key_identifier(encoded: &[u8]) -> Option<Vec<u8>> {
    let found = certificate(encoded)?;
    let extension = found.extensions.iter().find(|extension| extension.oid == SUBJECT_KEY_IDENTIFIER)?;
    Some(Reader::new(extension.value).expect(OCTET_STRING)?.body.to_vec())
}

/// CERT_FIND_SUBJECT_CERT の探すもの。`serial` は CERT_INFO の並び (小さい桁から)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wanted<'a> {
    /// 発行者の名前の DER。
    pub issuer: &'a [u8],
    /// 通し番号。
    pub serial: &'a [u8],
}

/// 入れ物が `at` 番目に列挙する証明書。Windows はメッセージの並びの後ろから列挙する (guest/sigcert.golden の chain)。
#[must_use]
pub fn enumerated<'d, 'a>(data: &'d SignedData<'a>, at: usize) -> Option<&'d Certificate<'a>> {
    data.certificates.iter().rev().nth(at)
}

/// 列挙の `from` 番目から、`wanted` の証明書の番号。
#[must_use]
pub fn find(data: &SignedData<'_>, wanted: Wanted<'_>, from: usize) -> Option<usize> {
    let matches = |certificate: &Certificate<'_>| certificate.issuer == wanted.issuer && certificate.serial.iter().rev().eq(wanted.serial.iter());
    data.certificates.iter().rev().enumerate().skip(from).find(|(_, certificate)| matches(certificate)).map(|(at, _)| at)
}
