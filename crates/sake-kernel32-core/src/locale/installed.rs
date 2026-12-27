//! LCID_INSTALLED の地域の表。
//!
//! (kernel32 の `EnumSystemLocalesA` が呼び返しへ渡す順と、`GetLocaleInfoA` の種類 LOCALE_ILANGUAGE・
//! LOCALE_SABBREVLANGNAME・LOCALE_SABBREVCTRYNAME・LOCALE_IDEFAULTCODEPAGE・LOCALE_IDEFAULTANSICODEPAGE・LOCALE_SENGLANGUAGE・
//! LOCALE_SENGCOUNTRY の値)。英語版の Windows 実機 (CI、ACP 1252) で測った guest/locales.golden の `enum.installed` の行を
//! 写したもの (表と golden が合うことは `the_table_matches_the_golden` が確かめる)。A 版のバイトは既定の ANSI コードページ
//! ではなくその地域のコードページの文字で、日本語版の Windows 実機 (ACP 932) でも同じバイト (C\xf4te d\x92Ivoire、M?ori)
//! なので、測ったバイトをそのまま持つ。

/// 英語の名前の A 版のバイト。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Name {
    /// 地域のコードページの文字で、既定の ANSI コードページによらない。
    Fixed(&'static [u8]),
    /// 地域にコードページが無く (LOCALE_IDEFAULTANSICODEPAGE が 0)、既定の ANSI コードページで変わる: 1252 (CI) と
    /// 932 (日本語版) で測ったバイト。
    BySystem {
        /// 1252 のバイト。
        western: &'static [u8],
        /// 932 のバイト。
        japanese: &'static [u8],
    },
}

/// 一つの地域。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Installed {
    /// 地域の番号 (LCID)。LOCALE_ILANGUAGE はその下の 16 ビットの 4 桁の小文字の 16 進。
    pub lcid: u32,
    /// LOCALE_SABBREVLANGNAME。
    pub language_abbrev: &'static [u8],
    /// LOCALE_SABBREVCTRYNAME。
    pub country_abbrev: &'static [u8],
    /// LOCALE_IDEFAULTCODEPAGE (OEM のコードページ、10 進)。
    pub oem: u16,
    /// LOCALE_IDEFAULTANSICODEPAGE (ANSI のコードページ、10 進)。
    pub ansi: u16,
    /// LOCALE_SENGLANGUAGE。
    pub language: Name,
    /// LOCALE_SENGCOUNTRY。
    pub country: Name,
}

mod list;

pub use list::INSTALLED;

/// LCID_ALTERNATE_SORTS の地域 (並べ方の違う地域の番号) を、Windows が呼び返しへ渡す順に。
pub static ALTERNATE_SORTS: [u32; 14] = [0x10407, 0x1040E, 0x40411, 0x10437, 0x1007F, 0x50804, 0x20804, 0x40C04, 0x41404, 0x21404, 0x51004, 0x21004, 0x30404, 0x40404];
