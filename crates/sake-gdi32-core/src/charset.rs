//! 文字セットとコードページとフォントの署名の対応 (`TranslateCharsetInfo`)。
//!
//! 全て Windows 実機 (guest/charset.golden と guest/gdifault.golden) で測った。組の表は golden から build.rs が作る。
//! 失敗は、組が無いだけなら最後のエラーを変えず、知らないロケールと他のフラグは ERROR_INVALID_PARAMETER を書く。

#[cfg(kani)]
mod proofs;

pub mod calls;
#[cfg(kani)]
mod proofs;

use sake_kernel32_core::codepage::CodePage;
use sake_num::{Absent, OrAbsent as _};

use crate::measures::primary_language;

include!(concat!(env!("OUT_DIR"), "/charset_table.rs"));

/// ロケールの組の、二つ目の語 (0x10000 より小さい一つ目の語のとき)。
const OEM_BITS: u32 = 0x0030_0030;

/// 文字セットの組 (CHARSETINFO の 0 でない欄)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Set {
    /// 文字セット。
    pub charset: u32,
    /// コードページ。
    pub page: u32,
    /// fsCsb の二語。
    pub bits: [u32; 2],
}

/// 組を引く鍵。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// 文字セット。
    Charset(u32),
    /// コードページ。
    Page(u32),
    /// fsCsb の一つ目の語。
    Bits(u32),
}

/// 鍵 `key` の組。
///
/// # 契約
/// - 拒む: 組が無ければ `None`
/// - 後: 鍵の欄が等しい組 (二つのビットや 0 の語はどの組とも等しくない)。二つ目の語は 0 @kani(gdi_charset_keys) @test(sake::guests charset::the_default_host_matches_windows)
#[must_use]
pub fn set_of(key: Key) -> Option<Set> {
    for (charset, page, bits) in CHARSETS {
        let same = match key {
            Key::Charset(wanted) => charset == wanted,
            Key::Page(wanted) => page == wanted,
            Key::Bits(wanted) => bits == wanted,
        };
        if same {
            return Some(Set { charset, page, bits: [bits, 0] });
        }
    }
    None
}

/// ロケールの組の、fsCsb の二つ目の語。
///
/// # 契約
/// - 後: 一つ目の語 `bits` が 0x10000 以上 (東アジアとタイ) ならその値、他は 0x300030 @kani(gdi_charset_oem)
#[must_use]
pub const fn oem_bits(bits: u32) -> u32 {
    if bits >= 0x1_0000 { bits } else { OEM_BITS }
}

/// ロケールの引き方の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// コードページ (0 は Unicode だけのロケール)。
    Page(u32),
    /// 知らないロケール。
    Unknown,
    /// 測っていない番号。
    Unmeasured,
}

/// ロケール `locale` のコードページ。`pages` は機械の既定の ANSI コードページ。
///
/// # 契約
/// - 後: LOCALE_NEUTRAL・LOCALE_USER_DEFAULT・LOCALE_SYSTEM_DEFAULT は機械のコードページ。測った範囲 (順番 0 と 1、0xA0 より前の言語、0x20 より前の地域) の番号は表のコードページか `Unknown`。範囲の外と、日本語の機械での言語 0 の他の番号は `Unmeasured` @kani(gdi_charset_place) @test(sake::guests charset::the_default_host_matches_windows)
#[must_use]
pub fn place(locale: u32, pages: CodePage) -> Place {
    let [_, high, sort, top] = locale.to_le_bytes();
    let primary = primary_language(locale);
    if top != 0 || sort > 1 || primary >= 0xA0 || high >= 0x80 {
        return Place::Unmeasured;
    }
    if pages == CodePage::Japanese {
        match (locale, primary) {
            (0 | 0x400 | 0x800, _) => return Place::Page(932),
            (_, 0) => return Place::Unmeasured,
            _ => {}
        }
    }
    match LOCALES.binary_search_by(|(known, _)| known.cmp(&locale)) {
        Ok(at) => LOCALES.get(at).map(|(_, page)| Place::Page(*page)).absent(Absent::NotFound, Place::Unknown),
        Err(_) => Place::Unknown,
    }
}
