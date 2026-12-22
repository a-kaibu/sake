//! 機械のフォントのファイルが無くても答えられる、寸法を全て測ったフォント (Arial など)。
//!
//! D3DX の書体 (D3DXCreateFont) は、選んだフォントの GetFontLanguageInfo・GetTextMetricsW・ScriptGetFontProperties だけを
//! 問う。その答えは Windows 実機の出力 (guest/dxfont.golden と日本語版の guest/dxfont.ja-golden) から build.rs が表にする
//! (build/dxfont.rs)。字の形は持たないので、描く関数と文字の幅を問う関数はこの表を使わない。

use crate::run::CodePage;
use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::Gdi32Case;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;

use super::font::Font;

/// DC に選んだフォントの、測った答え (今の ANSI コードページの Windows のもの)。
///
/// # 契約
/// - 拒む: [`Gdi::measured_font`] の拒むものなら `None`
/// - 後: 測ったフォントの答え @test(sake::guests dxfont::the_default_host_matches_windows) @test(sake::guests dxfont_matches_japanese_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Gdi>, u32) -> Option<&MeasuredFont>)]
pub(super) fn measured_of(ctx: &Ctx<'_, '_, Gdi>, dc: u32) -> Option<&'static MeasuredFont> {
    ctx.dll().measured_font(dc, ctx.core().code_page)
}

/// GetFontLanguageInfo: 選んだフォントの、文字の並べ替えや合成の要る性質の印。
///
/// # 契約
/// - 拒む: DC でないか、測っていないフォントなら `Unsupported`
/// - 後: 測ったフォントの印。最後のエラーは変えない @test(sake::guests dxfont::the_default_host_matches_windows) @test(sake::guests dxfont_matches_japanese_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
pub(super) fn get_font_language_info(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (u32,)) -> Result<Reply, End> {
    const API: &str = "GetFontLanguageInfo";
    let font = measured_of(ctx, dc).ok_or(unsupported(API, Gdi32Case::UnmeasuredLanguageInfo))?;
    Ok(Reply::Return(font.language))
}

#[cfg(kani)]
mod proofs;

/// 測ったフォント一つ: 論理フォントと、その答え。
#[derive(Debug, PartialEq, Eq)]
pub(in crate::win) struct MeasuredFont {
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
    pub(in crate::win) properties: [u32; 3],
}

include!(concat!(env!("OUT_DIR"), "/measured_fonts_table.rs"));

impl MeasuredFont {
    /// 頭の七語 `header` と名前 `face` の論理フォントを測ったものか。
    ///
    /// # 契約
    /// - 後: 七語が全て同じで、名前が長さも大文字と小文字も同じなら真 @kani(gdi_measured_font_row)
    ///
    /// 篩型で絞らない: 論理フォントはどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self, &[u32; 7], &[u8]) -> bool)]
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
#[flux_rs::spec(fn(&Font, CodePage) -> Option<&MeasuredFont>)]
fn find(font: &Font, page: CodePage) -> Option<&'static MeasuredFont> {
    let rows = match page {
        CodePage::Japanese => &JAPANESE_FONTS,
        CodePage::Western => &WESTERN_FONTS,
    };
    rows.iter().find(|row| row.is(font.header(), font.name()))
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
    #[flux_rs::spec(fn(&Self, u32, CodePage) -> Option<&MeasuredFont>)]
    pub(in crate::win) fn measured_font(&self, dc: u32, page: CodePage) -> Option<&'static MeasuredFont> {
        if dc == 0 {
            return None;
        }
        let state = self.dc_ref(crate::win::gdi32::Hgdi(dc))?;
        let crate::win::gdi32::Object::Font(logical, crate::win::gdi32::Life::Live) = self.get(state.font)? else {
            return None;
        };
        find(logical, page)
    }
}
