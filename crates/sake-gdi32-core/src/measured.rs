//! 機械のフォントのファイルが無くても答えられる、寸法を全て測ったフォント (Arial など)。
//!
//! D3DX の書体 (D3DXCreateFont) は、選んだフォントの GetFontLanguageInfo・GetTextMetricsW・ScriptGetFontProperties だけを
//! 問う。その答えは Windows 実機の出力 (guest/dxfont.golden と日本語版の guest/dxfont.ja-golden) から build.rs が表にする
//! (build/dxfont.rs)。字の形は持たないので、描く関数と文字の幅を問う関数はこの表を使わない。

use sake_kernel32_core::codepage::CodePage;

use crate::dc::Hgdi;
use crate::lettering::Lettering;
use crate::logfont::Font;

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;

/// 測ったフォント一つ: 論理フォントと、その答え。
#[derive(Debug, PartialEq, Eq)]
pub struct MeasuredFont {
    /// 論理フォント (LOGFONTA) の頭の七語。
    header: [u32; 7],
    /// 論理フォントの名前。
    face: &'static [u8],
    /// GetFontLanguageInfo の答え。
    pub language: u32,
    /// TEXTMETRICW の 60 バイト。頭の 11 語は TEXTMETRICA と同じ。
    pub wide: [u32; 15],
    /// TEXTMETRICA の 11 語の後の 9 バイト。
    pub tail: [u8; 9],
    /// SCRIPT_FONTPROPERTIES の cBytes の後の三語。
    pub properties: [u32; 3],
}

include!(concat!(env!("OUT_DIR"), "/measured_fonts_table.rs"));

impl MeasuredFont {
    /// 頭の七語 `header` と名前 `face` の論理フォントを測ったものか。
    ///
    /// # 契約
    /// - 後: 七語が全て同じで、名前が長さも大文字と小文字も同じなら真 @kani(gdi_measured_font_row)
    fn is(&self, header: &[u32; 7], face: &[u8]) -> bool {
        self.header == *header && self.face == face
    }
}

/// 論理フォント `font` の測った答え。
///
/// # 契約
/// - 拒む: コードページ `page` で測っていない論理フォントなら `None`
/// - 後: 頭の七語が同じで名前が大文字と小文字まで同じ、測ったフォント @test(sake::guests dxfont::the_default_host_matches_windows) @test(sake::guests japan::dxfont::the_japanese_host_matches_windows)
#[must_use]
pub fn find(font: &Font, page: CodePage) -> Option<&'static MeasuredFont> {
    row_of(page, font.header(), font.name())
}

/// コードページ `page` の Windows で測った、頭の七語 `header` と名前 `face` の論理フォント。
fn row_of(page: CodePage, header: &[u32; 7], face: &[u8]) -> Option<&'static MeasuredFont> {
    let rows = match page {
        CodePage::Japanese => &JAPANESE_FONTS,
        CodePage::Western => &WESTERN_FONTS,
    };
    rows.iter().find(|row| row.is(header, face))
}

/// DC `dc` に選んだフォントの測った答え (コードページ `page` の Windows のもの)。
///
/// # 契約
/// - 拒む: DC でない、フォントが生きていない、測っていない論理フォントなら `None`
/// - 後: 選んだ論理フォントの [`find`] の答え @test(a_dc_less_table_selects_no_measured_font) @test(sake::guests dxfont::the_default_host_matches_windows)
#[must_use]
pub fn selected(fonts: &dyn Lettering, dc: u32, page: CodePage) -> Option<&'static MeasuredFont> {
    let state = fonts.state(Hgdi(dc))?;
    find(fonts.font(state.font.handle())?, page)
}
