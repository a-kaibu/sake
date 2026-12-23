//! クリップボードの文字の形式 (CF_TEXT・CF_OEMTEXT・CF_UNICODETEXT) の間の変換。
//!
//! Windows 実機 (guest/clipboard2.golden) で測った規則:
//! - 元は、CF_TEXT は CF_UNICODETEXT・CF_OEMTEXT、CF_OEMTEXT は CF_UNICODETEXT・CF_TEXT、CF_UNICODETEXT は
//!   CF_TEXT・CF_OEMTEXT の順に、置いたものから選ぶ。
//! - CF_TEXT と CF_UNICODETEXT の間は CF_LOCALE の ANSI コードページで、大きさの全て (途中の 0 の後も) を変換する。
//!   CF_UNICODETEXT から CF_OEMTEXT は CF_LOCALE の OEM コードページ。
//! - CF_TEXT と CF_OEMTEXT の間は CF_LOCALE に依らず、CharToOemA・OemToCharA と同じ機械のコードページの写しで、最初の
//!   0 まで写し、残りは 0。CF_OEMTEXT から CF_UNICODETEXT は CF_TEXT を経る。
//! - 作った中身の最後の字は必ず 0 にする。

use super::board::Format;
use crate::run::CodePage;
use crate::win::kernel32::codepage::cp932::{self, Invalid};
use crate::win::kernel32::codepage::{CP932_INFO, encode_into, western, western_unit};
use crate::win::user32::bytemap::{Mapping, map};

/// 文字の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TextFormat {
    /// CF_TEXT。
    Ansi,
    /// CF_OEMTEXT。
    Oem,
    /// CF_UNICODETEXT。
    Wide,
}

/// 作る文字の形式の元。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Source {
    /// 元の形式。
    pub(super) from: TextFormat,
    /// 作る形式。
    pub(super) to: TextFormat,
}

impl TextFormat {
    /// 形式の番号。
    ///
    /// # 契約
    /// - 後: CF_TEXT 1・CF_OEMTEXT 7・CF_UNICODETEXT 13 @test(sake::guests clipboard::the_default_host_matches_windows)
    pub(super) const fn format(self) -> Format {
        match self {
            Self::Ansi => Format(1),
            Self::Oem => Format(7),
            Self::Wide => Format(13),
        }
    }

    /// 番号の文字の形式。
    ///
    /// # 契約
    /// - 拒む: 文字の形式でなければ `None`
    /// - 後: [`Self::format`] の逆 @kani(clipboard_text_formats_round_trip)
    pub(super) const fn of(format: Format) -> Option<Self> {
        match format {
            Format(1) => Some(Self::Ansi),
            Format(7) => Some(Self::Oem),
            Format(13) => Some(Self::Wide),
            Format(_) => None,
        }
    }

    /// 一字のバイト数。
    ///
    /// # 契約
    /// - 後: CF_UNICODETEXT は 2、他は 1
    ///
    /// 篩型で絞らない: 値は二つだけ (呼ぶ側は数えに使うだけ)
    #[flux_rs::spec(fn(Self) -> usize)]
    pub(super) const fn unit(self) -> usize {
        match self {
            Self::Ansi | Self::Oem => 1,
            Self::Wide => 2,
        }
    }
}

/// `wanted` を作る元。`ansi`・`oem`・`wide` はその形式を置いてあるか。
///
/// # 契約
/// - 拒む: 他の文字の形式を置いていなければ `None`
/// - 後: 元は `wanted` でない置いた形式。CF_TEXT と CF_OEMTEXT は CF_UNICODETEXT を先に、CF_UNICODETEXT は CF_TEXT を先に選ぶ @kani(clipboard_sources_are_placed)
///
/// 篩型で絞らない: 真偽はどの組でも (選ぶだけ)
#[flux_rs::spec(fn(TextFormat, bool, bool, bool) -> Option<Source>)]
pub(super) const fn source(wanted: TextFormat, ansi: bool, oem: bool, wide: bool) -> Option<Source> {
    let from = match wanted {
        TextFormat::Ansi | TextFormat::Oem if wide => TextFormat::Wide,
        TextFormat::Oem | TextFormat::Wide if ansi => TextFormat::Ansi,
        TextFormat::Ansi | TextFormat::Wide if oem => TextFormat::Oem,
        TextFormat::Ansi | TextFormat::Oem | TextFormat::Wide => return None,
    };
    Some(Source { from, to: wanted })
}

/// CF_LOCALE の地域の ANSI コードページ。
///
/// # 契約
/// - 拒む: 測っていない地域なら `None`
/// - 後: 米国の英語 (0x409) は 1252、日本語 (0x411) は 932 @test(sake::guests clipboard2::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> Option<CodePage>)]
pub(super) const fn locale_page(locale: u32) -> Option<CodePage> {
    match locale {
        0x0409 => Some(CodePage::Western),
        0x0411 => Some(CodePage::Japanese),
        _ => None,
    }
}

/// 機械のコードページ `machine` での、最初の 0 までの写し (残りは 0)。
///
/// # 契約
/// - 拒む: 写しの無いバイトなら `None`
/// - 後: 長さは同じで、最初の 0 までは [`map`]、後は 0 @test(sake::guests clipboard2::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], Mapping, CodePage) -> Option<Vec<u8>>)]
fn copied(bytes: &[u8], mapping: Mapping, machine: CodePage) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut ended = false;
    for byte in bytes {
        ended = ended || *byte == 0;
        out.push(if ended { 0 } else { map(machine, mapping, *byte)? });
    }
    Some(out)
}

/// 地域のコードページ `page` のバイトを UTF-16 にする。
///
/// # 契約
/// - 拒む: 932 の置き換える変換が失敗すれば `None`
/// - 後: MultiByteToWideChar(page, 0) と同じ単位の、小さい端のバイト @test(sake::guests clipboard2::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], CodePage) -> Option<Vec<u8>>)]
fn widened(bytes: &[u8], page: CodePage) -> Option<Vec<u8>> {
    let units: Vec<u16> = match page {
        CodePage::Western => bytes.iter().map(|byte| western_unit(*byte)).collect(),
        CodePage::Japanese => cp932::decode(bytes, Invalid::Replace).ok()?,
    };
    Some(crate::guest::le_bytes(&units))
}

/// UTF-16 のバイトを地域のコードページ `page` (`oem` ならその地域の OEM コードページ) のバイトにする。
///
/// # 契約
/// - 拒む: 1252 (OEM なら 437 とも) にそのままの字が無ければ `None` (似た字への置き換えは測っていない)
/// - 後: 932 は似た字への置き換えのある WideCharToMultiByte(932, 0) と同じバイト (OEM も 932)、他は表のそのままのバイト @test(sake::guests clipboard2::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], CodePage, bool) -> Option<Vec<u8>>)]
fn narrowed(bytes: &[u8], page: CodePage, oem: bool) -> Option<Vec<u8>> {
    let (pairs, _) = bytes.as_chunks::<2>();
    let units: Vec<u16> = pairs.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
    if page == CodePage::Japanese {
        let [default, _] = CP932_INFO.default_char;
        return Some(encode_into(&units, CodePage::Japanese, true, default, None).bytes);
    }
    let mut out = Vec::with_capacity(units.len());
    for unit in units {
        let ansi = western(unit)?;
        if !oem {
            out.push(ansi);
            continue;
        }
        let byte = map(CodePage::Western, Mapping::ToOem, ansi)?;
        if map(CodePage::Western, Mapping::ToChar, byte) != Some(ansi) {
            return None;
        }
        out.push(byte);
    }
    Some(out)
}

/// 文字の形式の中身 `bytes` を、別の文字の形式の中身にする。`page` は CF_LOCALE の、`machine` は機械のコードページ。
///
/// # 契約
/// - 拒む: 測っていない字を含めば `None`
/// - 後: 上の規則で変換し、最後の字を 0 にした中身 @test(sake::guests clipboard2::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], Source, CodePage, CodePage) -> Option<Vec<u8>>)]
pub(super) fn converted(bytes: &[u8], source: Source, page: CodePage, machine: CodePage) -> Option<Vec<u8>> {
    let mut out = match (source.from, source.to) {
        (TextFormat::Ansi, TextFormat::Oem) => copied(bytes, Mapping::ToOem, machine)?,
        (TextFormat::Oem, TextFormat::Ansi) => copied(bytes, Mapping::ToChar, machine)?,
        (TextFormat::Ansi, TextFormat::Wide) => widened(bytes, page)?,
        (TextFormat::Oem, TextFormat::Wide) => widened(&copied(bytes, Mapping::ToChar, machine)?, page)?,
        (TextFormat::Wide, TextFormat::Ansi) => narrowed(bytes, page, false)?,
        (TextFormat::Wide, TextFormat::Oem) => narrowed(bytes, page, true)?,
        (TextFormat::Ansi, TextFormat::Ansi) | (TextFormat::Oem, TextFormat::Oem) | (TextFormat::Wide, TextFormat::Wide) => bytes.to_vec(),
    };
    terminate(&mut out, source.to);
    Some(out)
}

/// 最後の字を 0 にする (Windows は置いた中身にも同じことをする。端数のバイトのある CF_UNICODETEXT は最後の 2 バイト)。
///
/// # 契約
/// - 後: 長さは同じで、最後の [`TextFormat::unit`] バイトが 0、他は同じ @test(sake::guests clipboard2::the_default_host_matches_windows) @kani(clipboard_text_is_terminated)
/// - 変える: bytes
///
/// 篩型で絞らない: 切れ端はどの長さでも (書くだけ)
#[flux_rs::spec(fn(&mut [u8], TextFormat))]
pub(super) fn terminate(bytes: &mut [u8], format: TextFormat) {
    let start = bytes.len().saturating_sub(format.unit());
    if let Some(tail) = bytes.get_mut(start..) {
        tail.fill(0);
    }
}
