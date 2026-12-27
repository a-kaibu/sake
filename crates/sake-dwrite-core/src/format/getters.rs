//! 作ったときの値とタブの幅を読む方法と、タブの幅を据える方法。

use sake_winapi::args::{ComObject, SingleBits};
use sake_winapi::step::{Answer, Halt};

use super::calls::{E_INVALIDARG, Formats, S_OK, Table, not_object};
use super::Shown;
use crate::real;

/// 読む方法 `shown` の答え。
///
/// # 契約
/// - 拒む: 形式でないポインタなら扱わない使い方
/// - 後: [`Format::shown`] の値 @test(tests::the_getters_answer_from_the_table) @test(sake::guests dwformat::the_default_host_matches_windows)
fn answer(table: &dyn Table, this: ComObject, shown: Shown) -> Result<Answer, Halt> {
    Ok(table.format(this).ok_or_else(not_object)?.shown(shown))
}

/// IDWriteTextFormat::GetFontWeight。
///
/// # Errors
/// 形式でないポインタ。
///
/// # 契約
/// - 後: 太さ @test(tests::the_getters_answer_from_the_table) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn get_font_weight(table: Formats<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    answer(table.0, this, Shown::Weight)
}

/// IDWriteTextFormat::GetFontStyle。
///
/// # Errors
/// 形式でないポインタ。
///
/// # 契約
/// - 後: 傾き @test(tests::the_getters_answer_from_the_table) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn get_font_style(table: Formats<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    answer(table.0, this, Shown::Style)
}

/// IDWriteTextFormat::GetFontStretch。
///
/// # Errors
/// 形式でないポインタ。
///
/// # 契約
/// - 後: 幅 @test(tests::the_getters_answer_from_the_table) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn get_font_stretch(table: Formats<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    answer(table.0, this, Shown::Stretch)
}

/// IDWriteTextFormat::GetFontSize。
///
/// # Errors
/// 形式でないポインタ。
///
/// # 契約
/// - 後: 大きさ (小数) @test(tests::the_getters_answer_from_the_table) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn get_font_size(table: Formats<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    answer(table.0, this, Shown::Size)
}

/// IDWriteTextFormat::GetIncrementalTabStop。
///
/// # Errors
/// 形式でないポインタ。
///
/// # 契約
/// - 後: タブの幅 (小数) @test(tests::the_getters_answer_from_the_table) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn get_incremental_tab_stop(table: Formats<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    answer(table.0, this, Shown::Tab)
}

/// IDWriteTextFormat::SetIncrementalTabStop。
///
/// # Errors
/// 形式でないポインタ。
///
/// # 契約
/// - 後: 0 より大きければタブの幅を据えて S_OK、他は E_INVALIDARG @test(tests::the_getters_answer_from_the_table) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn set_incremental_tab_stop(table: Formats<'_>, (this, width): (ComObject, SingleBits)) -> Result<Answer, Halt> {
    let format = table.0.format_mut(this).ok_or_else(not_object)?;
    if !real::positive(width.0) {
        return Ok(Answer::new(E_INVALIDARG));
    }
    format.tab = width.0;
    Ok(Answer::new(S_OK))
}
