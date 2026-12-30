//! 駆動部の説明 (ACMDRIVERDETAILSA/W) のバイト。決まりは Windows 実機 (guest/dxsound.golden・guest/acmadmin.golden・guest/acmedge.golden) で測った。
//!
//! ANSI と UTF-16 の構造体は、語と HICON の後ろに同じ数の文字の欄が並ぶ。

use sake_kernel32_core::codepage::CodePage;
use sake_mem::guest::le_bytes;
use sake_num::host_len;

use super::{Fields, Text, narrowed, text};
use crate::builtin::AcmDriver;
use crate::host::Layout;

#[cfg(kani)]
mod proofs;

/// szShortName・szLongName・szCopyright・szLicensing・szFeatures の文字の数。
const ROOMS: [u32; 5] = [32, 128, 80, 128, 512];
/// 五つの文字列の文字の数の和。
const LETTERS: u32 = {
    let [short, long, copyright, licensing, features] = ROOMS;
    short + long + copyright + licensing + features
};

/// 説明の初めに書くもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Head {
    /// cbStruct。
    pub size: u32,
    /// 絵を持つ駆動部の HICON。
    pub icon: u32,
}

/// 構造体のバイト数。
///
/// # 契約
/// - 後: 語と HICON の 40 バイトと、文字の欄 @kani(acm_details_sizes)
#[must_use]
pub const fn size(text: Text) -> u32 {
    Layout { head: 40, letters: LETTERS }.full(matches!(text, Text::Wide))
}

/// 駆動部 `driver` の説明の全てのバイト。cbStruct は `size`。
///
/// # 契約
/// - 拒む: 既定のコードページに直せない文字列なら `None`
/// - 後: cbStruct、語、HICON、五つの文字列。文字列の後ろは 0 @test(prop_the_descriptions_have_their_sizes) @test(sake::guests dxsound::the_default_host_matches_windows) @test(prop_the_descriptions_have_their_sizes) @test(sake::guests acmadmin::the_default_host_matches_windows)
#[must_use]
pub fn details(code_page: CodePage, driver: &AcmDriver, kind: Text, Head { size, icon }: Head) -> Option<Vec<u8>> {
    let icon = if driver.icon { icon } else { 0 };
    let mut bytes = le_bytes(&[size]);
    bytes.extend(le_bytes(&driver.words));
    bytes.extend(le_bytes(&[icon]));
    for (name, room) in driver.texts.iter().zip(ROOMS) {
        bytes.extend(text(code_page, name, kind, host_len(room))?);
    }
    Some(bytes)
}

/// 駆動部の答えた ACMDRIVERDETAILSW `block` を、文字の種類 `kind` の構造体にする。
///
/// # 契約
/// - 拒む: 既定のコードページに直せない文字列なら `None`
/// - 後: 語と HICON はそのまま。文字の欄は初めの 0 までを直し、後ろは 0 @test(prop_the_descriptions_have_their_sizes) @test(sake::guests acmuser::the_default_host_matches_windows)
#[must_use]
pub fn converted(code_page: CodePage, block: Vec<u8>, kind: Text) -> Option<Vec<u8>> {
    if kind == Text::Wide {
        return Some(block);
    }
    narrowed(code_page, &block, Fields { words: 40, rooms: &ROOMS })
}
