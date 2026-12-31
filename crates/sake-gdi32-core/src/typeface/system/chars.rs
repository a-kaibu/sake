//! 文字の寸法 (TEXTMETRICA・TEXTMETRICW) の、最初・最後・既定・区切りの文字。

use super::{ANSI_CHARSET, SHIFTJIS_CHARSET};
use sake_kernel32_core::codepage::CodePage;
use sake_font::sysface::CharRange;

/// 文字の寸法の tmFirstChar・tmLastChar・tmDefaultChar・tmBreakChar の出所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chars {
    /// 面の OS/2 の文字の範囲。
    Range(CharRange),
    /// 実機の TEXTMETRICA で測った四つ (面のファイルの無い MS Shell Dlg 2)。
    Measured([u8; 4]),
}

impl Chars {
    /// TEXTMETRICA の四つ。
    ///
    /// # 契約
    /// - 拒む: [`chars`] の拒む範囲は `None`
    /// - 後: 範囲なら [`chars`]、測ったものはそのまま @kani(gdi_chars_of_a_measured_face)
    #[must_use]
    pub const fn ansi(self, code_page: CodePage) -> Option<[u8; 4]> {
        match self {
            Chars::Range(range) => chars(range, code_page),
            Chars::Measured(measured) => Some(measured),
        }
    }

    /// TEXTMETRICW の四つ。
    ///
    /// # 契約
    /// - 拒む: [`wide_chars`] の拒む範囲と、TEXTMETRICA だけを測ったものは `None`
    /// - 後: 範囲なら [`wide_chars`] @kani(gdi_chars_of_a_measured_face)
    #[must_use]
    pub const fn wide(self, charset: u8, code_page: CodePage) -> Option<[u16; 4]> {
        match self {
            Chars::Range(range) => wide_chars(range, charset, code_page),
            Chars::Measured(_) => None,
        }
    }
}

/// TEXTMETRICA の tmFirstChar・tmLastChar・tmDefaultChar・tmBreakChar: OS/2 の (usFirstCharIndex, usLastCharIndex) と既定の ANSI コードページから。
///
/// # 契約
/// - 拒む: usFirstCharIndex が 0 でも (1252 の) 13 か 0x20 でもないか、usLastCharIndex が 0xFF より小さい面は測っていないので `None`
/// - 後: 最初が 0 なら 0・0xFF・既定の文字・2。既定の文字は 1252 なら 1 (Windows 実機 guest/sysfont.golden)、932 なら 0xA5 (U+FF65。guest/fontsubst.ja-golden)。最初が 13 なら 11・0xFF・12・13 (guest/msgbox.golden)、0x20 なら 0x1E・0xFF・0x1F・0x20 @test(sake::guests shellsnap::the_default_host_matches_windows) @kani(gdi_system_chars) @test(sake::guests msgbox::the_default_host_matches_windows) @test(sake::guests sysfont::the_default_host_matches_windows) @test(sake::guests japan::fontsubst::the_japanese_host_matches_windows)
pub const fn chars(range: CharRange, code_page: CodePage) -> Option<[u8; 4]> {
    if range.last < 0xFF {
        return None;
    }
    match (range.first, code_page) {
        (0, CodePage::Japanese) => Some([0, 0xFF, 0xA5, 2]),
        (0, CodePage::Western) => Some([0, 0xFF, 1, 2]),
        // Segoe UI (usFirstCharIndex が 13): 最初は 2 つ前、既定と区切りはその次の 2 つ (guest/msgbox.golden)。
        (13, CodePage::Western) => Some([11, 0xFF, 12, 13]),
        // Microsoft Sans Serif (usFirstCharIndex が 0x20): 同じく 2 つ前が最初 (guest/shellsnap.golden)。
        (0x20, CodePage::Western) => Some([0x1E, 0xFF, 0x1F, 0x20]),
        _ => None,
    }
}

/// TEXTMETRICW の tmFirstChar・tmLastChar・tmDefaultChar・tmBreakChar: OS/2 の (usFirstCharIndex, usLastCharIndex)・頼んだ文字集合・既定のコードページから。
///
/// Windows 実機 (guest/meiryow.ja-golden のメイリオ、guest/fontfilew.ja-golden の SHIFTJIS_CHARSET を頼んだ ＭＳ ゴシック と kz、guest/outlinetm.ja-golden の ANSI_CHARSET も頼んだ三つの面): 最初と最後は OS/2 のまま、
/// 既定の文字は 932 なら U+FF65、区切りの文字は最初が 0 なら 2、0x20 なら 0x20。コードページ 1252 の Windows で測った最初が 0 の面の既定の文字は 1、
/// 0x20 の面 (guest/verdana.golden) は 0x1F と区切り 0x20。
///
/// # 契約
/// - 拒む: ANSI_CHARSET と SHIFTJIS_CHARSET の他の文字集合、最初が 0 と 0x20 と (1252 の) 13 でない面は測っていないので `None`
/// - 後: (最初, 最後, 既定, 区切り) @kani(gdi_system_wide_chars) @test(sake::guests japan::fontfilew::the_japanese_host_matches_windows) @test(sake::guests japan::outlinetm::the_japanese_host_matches_windows) @test(sake::guests verdana::the_default_host_matches_windows)
#[must_use]
pub const fn wide_chars(range: CharRange, charset: u8, code_page: CodePage) -> Option<[u16; 4]> {
    if !matches!(charset, ANSI_CHARSET | SHIFTJIS_CHARSET) {
        return None;
    }
    let (default, brk) = match (range.first, code_page) {
        (0, CodePage::Japanese) => (0xFF65, 2),
        (0x20, CodePage::Japanese) => (0xFF65, 0x20),
        (0, CodePage::Western) => (1, 2),
        // Verdana (usFirstCharIndex が 0x20、guest/verdana.golden)。
        (0x20, CodePage::Western) => (0x1F, 0x20),
        // Segoe UI (usFirstCharIndex が 13、guest/fontcell.golden)。
        (13, CodePage::Western) => (12, 13),
        _ => return None,
    };
    Some([range.first, range.last, default, brk])
}
