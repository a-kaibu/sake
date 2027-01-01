//! 字の並びの大きさの関数の表 ([`sake_gdi32_core::ansispan`]) と、user32 の DrawTextW が引く寸法 ([`sake_gdi32_core::ruler`])。

use sake::end::End;
use sake::run::CodePage;
use sake::win::api::{Api, api};
use sake::win::step::ended;
pub use sake_gdi32_core::ansispan::Measured;
use sake_gdi32_core::{ansispan, ruler, shaping, textmetrics};
pub use sake_gdi32_core::ruler::stock;

use super::tables::lettered;
use crate::Gdi;

/// 字の並びの大きさの関数。
pub static APIS: [Api; 2] = [
    api!(Gdi32, "GetTextExtentPoint32A", pure(lettered) ansispan::get_text_extent_point32_a),
    api!(Gdi32, "GetTextExtentPointA", narrow pure(lettered) ansispan::get_text_extent_point32_a),
];

/// DrawTextW が使う、DC に選んだフォントの文字の列の高さと平均の幅 ([`ruler::cell`])。
///
/// # 契約
/// - 拒む: [`ruler::cell`] の拒むもの
/// - 後: [`ruler::cell`] の答え @test(sake::guests japan::drawcalc::the_japanese_host_matches_windows)
pub fn cell(gdi: &Gdi, api: &'static str, dc: u32) -> Result<(i32, i32), End> {
    ruler::cell(gdi, dc).map_err(|halt| ended(api, halt))
}

/// DrawTextW が使う、UTF-16 の文字 `unit` の幅 ([`ruler::letter`])。
///
/// # 契約
/// - 拒む: [`ruler::letter`] の拒むもの
/// - 後: [`ruler::letter`] の答え @test(sake::guests japan::wiztext::the_japanese_host_matches_windows)
pub fn letter(gdi: &Gdi, api: &'static str, dc: u32, code_page: CodePage, unit: u16) -> Result<i32, End> {
    ruler::letter(gdi, dc, code_page, unit).map_err(|halt| ended(api, halt))
}

/// DrawText が字ごとの送り幅へ足す詰め幅 ([`shaping::drawn_kerns`])。
///
/// # 契約
/// - 拒む: [`shaping::drawn_kerns`] の拒むもの
/// - 後: [`shaping::drawn_kerns`] の答え @test(sake::guests kernpair::the_default_host_matches_windows)
pub fn kerns(gdi: &Gdi, api: &'static str, dc: u32, letters: &[u16]) -> Result<Vec<i32>, End> {
    shaping::drawn_kerns(gdi, dc, letters).map_err(|halt| ended(api, halt))
}

/// DC `dc` の選んだフォントでの文字列 `bytes` の幅と、文字の高さ ([`ruler::size`])。
///
/// # 契約
/// - 拒む: [`ruler::size`] の拒むもの
/// - 後: [`ruler::size`] の答え @test(sake::guests drawtext::the_default_host_matches_windows)
pub fn size(gdi: &Gdi, api: &'static str, dc: u32, bytes: &[u8]) -> Result<(i32, i32), End> {
    ruler::size(gdi, dc, bytes).map_err(|halt| ended(api, halt))
}

/// DC に選んだフォントの tmHeight と tmAveCharWidth ([`textmetrics::line_cell`]。TrueType の登録した書体も答える)。
///
/// # 契約
/// - 拒む: [`textmetrics::line_cell`] の拒むもの
/// - 後: [`textmetrics::line_cell`] の答え @test(sake::guests tabpaint::the_default_host_matches_windows)
pub fn line_cell(gdi: &Gdi, api: &'static str, dc: u32) -> Result<(i32, i32), End> {
    textmetrics::line_cell(gdi, dc).map_err(|halt| ended(api, halt))
}
