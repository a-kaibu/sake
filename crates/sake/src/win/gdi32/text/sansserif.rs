//! 日本語版 Windows のビットマップの書体 "MS Sans Serif" (sserife.fon)。TrueType の面ではなく、大きさごとの点の像だけを持つ。
//!
//! 808 の日本語版 Windows (guest/wizfont.ja-golden・guest/wiztext.ja-golden) で測った規則:
//! - 高さ -11 と -12 は同じ 13 画素の像を選ぶ (tmHeight 13、tmAscent 11、tmAveCharWidth 5、文字集合は ANSI_CHARSET)。
//! - 字は 1252 のバイト。二バイトの文字も一バイトずつ並べ、幅はバイトの幅の和になる。
//!
//! 寸法と幅の表 (`OUT_DIR/raster_table.rs`) は build.rs が guest/wiztext.ja-golden から作る。

use super::font::Font;
use crate::run::CodePage;

include!(concat!(env!("OUT_DIR"), "/raster_table.rs"));

/// 書体の名前。
pub(super) const NAME: &[u8] = b"MS Sans Serif";
/// 文字の列の高さ (tmHeight)。
pub(super) const HEIGHT: i32 = RASTER_HEIGHT;
/// 平均の幅 (tmAveCharWidth)。
pub(super) const AVERAGE: i32 = RASTER_AVERAGE;
/// TEXTMETRICA の 53 バイト。
pub(super) const METRICS: [u8; 53] = RASTER_METRICS;

/// 名前 `face` (最初の NUL まで) を既定のコードページ `code_page` の Windows がこの書体に結ぶか。
///
/// # 契約
/// - 後: 932 で、名前が ASCII の大文字と小文字を除いて同じなら真 (1252 の Windows では測っていないので偽) @test(sake::wizard wizfont_matches_japanese_windows)
///
/// 篩型で絞らない: 名前はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(&[u8], CodePage) -> bool)]
pub(super) fn is_named(face: &[u8], code_page: CodePage) -> bool {
    code_page == CodePage::Japanese && face.split(|&byte| byte == 0).next().unwrap_or_default().eq_ignore_ascii_case(NAME)
}

/// 測った論理フォントの形 (高さ・太さ・文字集合) か。
///
/// # 契約
/// - 後: 高さが -11 か -12、太さが 0 か 400、文字集合が DEFAULT_CHARSET (1) なら真 @kani(gdi_raster_measured) @test(sake::wizard wizfont_matches_japanese_windows)
///
/// 篩型で絞らない: 欄はどの値でも (比べるだけ)
#[flux_rs::spec(fn(i32, u32, u8) -> bool)]
const fn is_measured_shape(height: i32, weight: u32, charset: u8) -> bool {
    matches!(height, -12 | -11) && matches!(weight, 0 | 400) && charset == 1
}

/// 論理フォント `logical` の全ての欄が測った形か。
///
/// # 契約
/// - 後: [`is_measured_shape`] で、幅・傾き・斜体・下線・打ち消し線・品質が 0 なら真 @test(sake::wizard wizfont_matches_japanese_windows)
///
/// 篩型で絞らない: 論理フォントはどの値でも (比べるだけ)
#[flux_rs::spec(fn(&Font) -> bool)]
pub(super) const fn is_measured(logical: &Font) -> bool {
    is_measured_shape(logical.effective_height(), logical.weight(), logical.charset())
        && logical.width() == 0
        && logical.quality() == 0
        && !logical.is_turned()
        && !logical.is_italic()
        && !logical.is_decorated()
}

/// バイト `byte` の文字の送り幅。
///
/// # 契約
/// - 拒む: 測っていないバイト (制御文字 (0x7F は測った) と 0xFD 以上) は `None`
/// - 後: 測った幅 @test(sake::wizard wiztext_matches_japanese_windows)
///
/// 篩型で絞らない: バイトはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u8) -> Option<i32>)]
pub(super) fn advance(byte: u8) -> Option<i32> {
    RASTER_ADVANCES.get(usize::from(byte)).copied().filter(|width| *width != 0xFF).map(i32::from)
}

#[cfg(kani)]
mod proofs;
