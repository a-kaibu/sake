//! 機械のフォントのファイルが無くても答えられる、寸法を全て測ったフォント (Arial など)。
//!
//! D3DX の書体 (D3DXCreateFont) は、選んだフォントの GetFontLanguageInfo・GetTextMetricsW・ScriptGetFontProperties だけを
//! 問う。その答えは Windows 実機の出力 (guest/dxfont.golden と日本語版の guest/dxfont.ja-golden) から build.rs が表にする
//! (build/dxfont.rs)。字の形は持たないので、描く関数と文字の幅を問う関数はこの表を使わない。

use sake_save::{Input, LoadError, Save, Writer};
use sake_save::shape::{Shape, Shapes};

use sake::run::CodePage;
use sake::win::ctx::Ctx;
use crate::Gdi;

use super::font::Font;

/// DC に選んだフォントの、測った答え (今の ANSI コードページの Windows のもの)。
///
/// # 契約
/// - 拒む: [`Gdi::measured_font`] の拒むものなら `None`
/// - 後: 測ったフォントの答え @test(sake::guests dxfont::the_default_host_matches_windows) @test(sake::guests dxfont_matches_japanese_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
pub(super) fn measured_of(ctx: &Ctx<'_, '_, Gdi>, dc: u32) -> Option<&'static MeasuredFont> {
    ctx.dll().measured_font(dc, ctx.core().code_page)
}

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
    pub(super) language: u32,
    /// TEXTMETRICW の 60 バイト。頭の 11 語は TEXTMETRICA と同じ。
    pub(super) wide: [u32; 15],
    /// TEXTMETRICA の 11 語の後の 9 バイト。
    pub(super) tail: [u8; 9],
    /// SCRIPT_FONTPROPERTIES の cBytes の後の三語。
    pub properties: [u32; 3],
}

include!(concat!(env!("OUT_DIR"), "/measured_fonts_table.rs"));

impl MeasuredFont {
    /// 論理フォントの頭の七語。
    ///
    /// # 契約
    /// - 後: 測ったときの七語 @test(sake::guests dxfont::the_default_host_matches_windows)
    pub(super) const fn header(&self) -> &[u32; 7] {
        &self.header
    }

    /// 論理フォントの名前。
    ///
    /// # 契約
    /// - 後: 測ったときの名前 @test(sake::guests dxfont::the_default_host_matches_windows)
    pub(super) const fn face(&self) -> &'static [u8] {
        self.face
    }

    /// 頭の七語 `header` と名前 `face` の論理フォントを測ったものか。
    ///
    /// # 契約
    /// - 後: 七語が全て同じで、名前が長さも大文字と小文字も同じなら真 @kani(gdi_measured_font_row)
    ///
    /// 篩型で絞らない: 論理フォントはどの値でも (比べるだけ)
    fn is(&self, header: &[u32; 7], face: &[u8]) -> bool {
        self.header == *header && self.face == face
    }
}

/// 論理フォント `font` の測った答え。
///
/// # 契約
/// - 拒む: コードページ `page` で測っていない論理フォントなら `None`
/// - 後: 頭の七語が同じで名前が大文字と小文字まで同じ、測ったフォント @test(sake::guests dxfont::the_default_host_matches_windows) @test(sake::guests dxfont_matches_japanese_windows)
///
/// 篩型で絞らない: 論理フォントはどの値でも (表と比べるだけ)
pub(super) fn find(font: &Font, page: CodePage) -> Option<&'static MeasuredFont> {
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

/// 測ったコードページと論理フォントで書く。
impl Save for &'static MeasuredFont {
    fn save(&self, out: &mut Writer) {
        let page = [CodePage::Western, CodePage::Japanese].into_iter().find(|page| row_of(*page, &self.header, self.face) == Some(self));
        (page, self.header, self.face.to_vec()).save(out);
    }

    fn load(input: Input<'_>) -> Result<&'static MeasuredFont, LoadError> {
        let (page, header, face) = <(Option<CodePage>, [u32; 7], Vec<u8>)>::load(input)?;
        row_of(page.ok_or(LoadError::Newer)?, &header, &face).ok_or(LoadError::Newer)
    }

    fn shape(shapes: &Shapes) -> Shape {
        <(Option<CodePage>, [u32; 7], Vec<u8>)>::shape(shapes)
    }
}

impl Gdi {
    /// DC `dc` に選んだフォントの測った答え。
    ///
    /// # 契約
    /// - 拒む: DC でない、フォントが生きていない、測っていない論理フォントなら `None`
    /// - 後: 選んだ論理フォントの [`find`] の答え @test(sake::guests dxfont::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[must_use]
    pub fn measured_font(&self, dc: u32, page: CodePage) -> Option<&'static MeasuredFont> {
        if dc == 0 {
            return None;
        }
        let state = self.dc_ref(crate::Hgdi(dc))?;
        let crate::Object::Font(logical, crate::Life::Live) = self.get(state.font.handle())? else {
            return None;
        };
        find(logical, page)
    }
}

#[cfg(test)]
mod tests {
    use super::{JAPANESE_FONTS, MeasuredFont, WESTERN_FONTS};

    /// 表の全てのフォントは、保存して読むと同じ行に戻る。
    #[test]
    fn every_measured_font_loads_as_itself() {
        for row in WESTERN_FONTS.iter().chain(JAPANESE_FONTS.iter()) {
            let same: &'static MeasuredFont = sake_save::read(&sake_save::write(&row)).unwrap();
            assert_eq!(same, row);
        }
    }
}
