//! CryptQueryObject がファイルの中身から何を見つけるか、と渡すハンドルの値。
//!
//! Windows 実機の値は guest/sigquery.golden。

use crate::signed;

pub mod object;
#[cfg(test)]
mod tests;

/// CERT_QUERY_CONTENT_FLAG_PKCS7_SIGNED_EMBED。
pub const EMBEDDED_CONTENT: u32 = 0x400;
/// CERT_QUERY_FORMAT_FLAG_BINARY。
const BINARY_FORMAT: u32 = 2;
/// 見つけた署名の符号の型 (X509_ASN_ENCODING | PKCS_7_ASN_ENCODING)。
pub const ENCODING: u32 = 0x0001_0001;
/// CERT_QUERY_CONTENT_PKCS7_SIGNED_EMBED。
pub const CONTENT: u32 = 10;
/// CERT_QUERY_FORMAT_BINARY。
pub const FORMAT: u32 = 1;
/// 初めに渡すハンドルと、次との間。
const FIRST_HANDLE: u32 = 0x00c0_0000;
const HANDLE_STEP: u32 = 8;

/// ファイルの中身を調べた答え。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found<'a> {
    /// 埋め込まれた署名の PKCS#7。
    Signed(&'a [u8]),
    /// 求めた種類のものは無い。
    Absent,
    /// 求めた種類を読まないと答えられない中身。
    Unread,
}

/// 求めた書式 `formats` がバイナリを含むか。含まなければ CryptQueryObject は出力に触れずに失敗する。
#[must_use]
pub const fn reads_binary(formats: u32) -> bool {
    formats & BINARY_FORMAT != 0
}

/// 中身 `file` に、求めた種類 `contents` のものを探す。
#[must_use]
pub fn find(file: &[u8], contents: u32) -> Found<'_> {
    let image = file.starts_with(b"MZ");
    match signed::embedded(file) {
        Some(message) if contents & EMBEDDED_CONTENT != 0 => match signed::signed_data(message) {
            Some(_) => Found::Signed(message),
            None => Found::Unread,
        },
        // PE のファイルは埋め込まれた署名の他の種類にならない。他のファイルは、埋め込みだけを求めれば何も無い。
        _ if image || contents == EMBEDDED_CONTENT => Found::Absent,
        _ => Found::Unread,
    }
}

/// `made` 個を渡した後に渡すハンドル。尽きれば `None`。
#[must_use]
pub fn handle(made: u32) -> Option<u32> {
    made.checked_mul(HANDLE_STEP)?.checked_add(FIRST_HANDLE)
}
