//! 文字の形式 (CF_TEXT・CF_OEMTEXT・CF_UNICODETEXT) の番号、作る元の選び方、終わりの 0。中身の変換は `sake-user32`。

use super::Format;

/// 文字の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextFormat {
    /// CF_TEXT。
    Ansi,
    /// CF_OEMTEXT。
    Oem,
    /// CF_UNICODETEXT。
    Wide,
}

/// 作る文字の形式の元。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source {
    /// 元の形式。
    pub from: TextFormat,
    /// 作る形式。
    pub to: TextFormat,
}

impl TextFormat {
    /// 形式の番号。
    ///
    /// # 契約
    /// - 後: CF_TEXT 1・CF_OEMTEXT 7・CF_UNICODETEXT 13 @test(sake::guests clipboard::the_default_host_matches_windows)
    #[must_use]
    pub const fn format(self) -> Format {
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
    #[must_use]
    pub const fn of(format: Format) -> Option<Self> {
        match format {
            Format(1) => Some(Self::Ansi),
            Format(7) => Some(Self::Oem),
            Format(13) => Some(Self::Wide),
            Format(_) => None,
        }
    }

    /// 一字のバイト数。
    #[must_use]
    pub const fn unit(self) -> usize {
        match self {
            Self::Ansi | Self::Oem => 1,
            Self::Wide => 2,
        }
    }
}

/// 文字の形式ごとの有無。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Texts {
    /// CF_TEXT。
    pub ansi: bool,
    /// CF_OEMTEXT。
    pub oem: bool,
    /// CF_UNICODETEXT。
    pub wide: bool,
}

/// `wanted` を作る元。`placed` はその形式を置いてあるか。
///
/// # 契約
/// - 拒む: 他の文字の形式を置いていなければ `None`
/// - 後: 元は `wanted` でない置いた形式。CF_TEXT と CF_OEMTEXT は CF_UNICODETEXT を先に、CF_UNICODETEXT は CF_TEXT を先に選ぶ @kani(clipboard_sources_are_placed)
///
/// 篩型で絞らない: 真偽はどの組でも (選ぶだけ)
#[must_use]
pub const fn source(wanted: TextFormat, placed: Texts) -> Option<Source> {
    let Texts { ansi, oem, wide } = placed;
    let from = match wanted {
        TextFormat::Ansi | TextFormat::Oem if wide => TextFormat::Wide,
        TextFormat::Oem | TextFormat::Wide if ansi => TextFormat::Ansi,
        TextFormat::Ansi | TextFormat::Wide if oem => TextFormat::Oem,
        TextFormat::Ansi | TextFormat::Oem | TextFormat::Wide => return None,
    };
    Some(Source { from, to: wanted })
}

/// 最後の字を 0 にする (Windows は置いた中身にも同じことをする。端数のバイトのある CF_UNICODETEXT は最後の 2 バイト)。
///
/// # 契約
/// - 後: 長さは同じで、最後の [`TextFormat::unit`] バイトが 0、他は同じ @test(sake::guests clipboard2::the_default_host_matches_windows) @kani(clipboard_text_is_terminated)
/// - 変える: bytes
///
/// 篩型で絞らない: 切れ端はどの長さでも (書くだけ)
#[flux_rs::spec(fn(&mut [u8], TextFormat))]
pub fn terminate(bytes: &mut [u8], format: TextFormat) {
    let start = bytes.len().saturating_sub(format.unit());
    if let Some(tail) = bytes.get_mut(start..) {
        tail.fill(0);
    }
}
