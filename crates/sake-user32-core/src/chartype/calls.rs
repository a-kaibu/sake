//! IsCharAlpha・IsCharAlphaNumeric・IsCharUpper・IsCharLower の A と W。

use sake_kernel32_core::codepage::CodePage;
use sake_winapi::args::{Number, WideUnit};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use super::{C1_ALPHA, C1_DIGIT, C1_LOWER, C1_UPPER, ansi_unit, is_kind};

/// 真偽の答え。
const fn answer(yes: bool) -> Result<Answer, Halt> {
    Ok(Answer::new(if yes { TRUE } else { FALSE }))
}

/// 引数の下位のバイトを `pages` の一バイトの文字に読んで引く。
fn byte_kind(pages: CodePage, Number(text): Number, wanted: u16) -> Result<Answer, Halt> {
    let [byte, ..] = text.to_le_bytes();
    answer(ansi_unit(pages, byte).is_some_and(|unit| is_kind(unit, wanted)))
}

/// 引数の下位の語の字で引く。
fn unit_kind(text: u32, wanted: u16) -> Result<Answer, Halt> {
    let [low, high, ..] = text.to_le_bytes();
    answer(is_kind(u16::from_le_bytes([low, high]), wanted))
}

/// is_char_alpha の A。
///
/// # 契約
/// - 後: 下位のバイトの文字が英字なら TRUE、先頭のバイトか文字の無いバイトなら FALSE @test(sake::guests chartype::the_default_host_matches_windows) @test(sake::guests japan::chartype::the_japanese_host_matches_windows)
pub fn is_char_alpha_a(pages: CodePage, (text,): (Number,)) -> Result<Answer, Halt> {
    byte_kind(pages, text, C1_ALPHA)
}

/// is_char_alpha の W。
///
/// # 契約
/// - 後: 下位の語が仮名を除く英字なら TRUE @test(sake::guests chartype::the_default_host_matches_windows)
pub fn is_char_alpha_w((): (), (text,): (WideUnit,)) -> Result<Answer, Halt> {
    unit_kind(text.0, C1_ALPHA)
}

/// is_char_alpha_numeric の A。
///
/// # 契約
/// - 後: 下位のバイトの文字が英字か数字なら TRUE、先頭のバイトか文字の無いバイトなら FALSE @test(sake::guests chartype::the_default_host_matches_windows) @test(sake::guests japan::chartype::the_japanese_host_matches_windows)
pub fn is_char_alpha_numeric_a(pages: CodePage, (text,): (Number,)) -> Result<Answer, Halt> {
    byte_kind(pages, text, C1_ALPHA | C1_DIGIT)
}

/// is_char_alpha_numeric の W。
///
/// # 契約
/// - 後: 下位の語が英字か数字なら TRUE @test(sake::guests dlgtextw::the_default_host_matches_windows)
pub fn is_char_alpha_numeric_w((): (), (text,): (WideUnit,)) -> Result<Answer, Halt> {
    unit_kind(text.0, C1_ALPHA | C1_DIGIT)
}

/// is_char_upper の A。
///
/// # 契約
/// - 後: 下位のバイトの文字が大文字なら TRUE、先頭のバイトか文字の無いバイトなら FALSE @test(sake::guests chartype::the_default_host_matches_windows) @test(sake::guests japan::chartype::the_japanese_host_matches_windows)
pub fn is_char_upper_a(pages: CodePage, (text,): (Number,)) -> Result<Answer, Halt> {
    byte_kind(pages, text, C1_UPPER)
}

/// is_char_upper の W。
///
/// # 契約
/// - 後: 下位の語が大文字なら TRUE @test(sake::guests dlgtextw::the_default_host_matches_windows)
pub fn is_char_upper_w((): (), (text,): (WideUnit,)) -> Result<Answer, Halt> {
    unit_kind(text.0, C1_UPPER)
}

/// is_char_lower の A。
///
/// # 契約
/// - 後: 下位のバイトの文字が小文字なら TRUE、先頭のバイトか文字の無いバイトなら FALSE @test(sake::guests chartype::the_default_host_matches_windows) @test(sake::guests japan::chartype::the_japanese_host_matches_windows)
pub fn is_char_lower_a(pages: CodePage, (text,): (Number,)) -> Result<Answer, Halt> {
    byte_kind(pages, text, C1_LOWER)
}

/// is_char_lower の W。
///
/// # 契約
/// - 後: 下位の語が小文字なら TRUE @test(sake::guests dlgtextw::the_default_host_matches_windows)
pub fn is_char_lower_w((): (), (text,): (WideUnit,)) -> Result<Answer, Halt> {
    unit_kind(text.0, C1_LOWER)
}
