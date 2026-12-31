//! 駆動部の説明 (ACMDRIVERDETAILSA/W) のバイト。決まりは Windows 実機 (guest/dxsound.golden・guest/acmadmin.golden・guest/acmedge.golden) で測った。
//!
//! ANSI と UTF-16 の構造体は、語と HICON の後ろに同じ数の文字の欄が並ぶ。

use sake_winapi::encoding::Encoding;
use sake_kernel32_core::codepage::CodePage;
use sake_mem::guest::le_bytes;
use sake_num::host_len;
use sake_winapi::word::Word;

use super::{Fields, narrowed, text};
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
    /// プログラムの番地の幅。hicon の欄の大きさが決まる。
    pub width: Word,
}

/// 語と HICON のバイト数。msacm.h は詰めて並べるので、x64 は 8 バイトの hicon が 36 バイト目に、文字の欄が 44 バイト目から並ぶ。
const fn head(width: Word) -> u32 {
    match width {
        Word::Narrow => 40,
        Word::Wide => 44,
    }
}

/// 構造体のバイト数。
///
/// # 契約
/// - 後: 語と HICON と、文字の欄 @kani(acm_details_sizes)
#[must_use]
pub const fn size(text: Encoding, width: Word) -> u32 {
    Layout { head: head(width), letters: LETTERS }.full(matches!(text, Encoding::Wide))
}

/// 駆動部 `driver` の説明の全てのバイト。cbStruct は `size`。
///
/// # 契約
/// - 拒む: 既定のコードページに直せない文字列なら `None`
/// - 後: cbStruct、語、HICON、五つの文字列。文字列の後ろは 0 @test(prop_the_descriptions_have_their_sizes) @test(sake::guests dxsound::the_default_host_matches_windows) @test(prop_the_descriptions_have_their_sizes) @test(sake::guests acmadmin::the_default_host_matches_windows)
#[must_use]
pub fn details(code_page: CodePage, driver: &AcmDriver, kind: Encoding, Head { size, icon, width }: Head) -> Option<Vec<u8>> {
    let icon = if driver.icon { icon } else { 0 };
    let mut bytes = le_bytes(&[size]);
    bytes.extend(le_bytes(&driver.words));
    bytes.extend(le_bytes(&[icon]));
    // x64 の hicon は 8 バイト (HICON の値は正なので上の 4 バイトは 0)。
    bytes.resize(host_len(head(width)), 0);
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
pub fn converted(code_page: CodePage, block: Vec<u8>, kind: Encoding, width: Word) -> Option<Vec<u8>> {
    if kind == Encoding::Wide {
        return Some(block);
    }
    narrowed(code_page, &block, Fields { words: host_len(head(width)), rooms: &ROOMS })
}
