//! 番号と真偽と小数の性質を据える・読む方法。形式の値を変えるだけで、ゲストのメモリには触れない。

use sake_winapi::args::{Bool32, ComObject, EnumNumber};
use sake_winapi::step::{Answer, Halt};

use super::{Choice, Format};
use crate::cases::DwriteCase;

/// S_OK。
pub(super) const S_OK: u32 = 0;
/// E_INVALIDARG。
pub(super) const E_INVALIDARG: u32 = 0x8007_0057;

/// オブジェクトの表の、形式の引き方。レイアウトは自分の全体の形式。
pub trait Table {
    /// ポインタ `this` の形式。形式でもレイアウトでもなければ `None`。
    fn format(&self, this: ComObject) -> Option<&Format>;
    /// ポインタ `this` の形式を、書き換えられる形で。レイアウトの測った結果は捨てる。
    fn format_mut(&mut self, this: ComObject) -> Option<&mut Format>;
}

/// 方法が借りる、オブジェクトの表。
pub struct Formats<'a>(pub &'a mut dyn Table);

/// 形式でないポインタの扱わない使い方。
pub(super) fn not_object() -> Halt {
    Halt::Refused(DwriteCase::NotObject.into())
}

/// 性質 `choice` を据える。
///
/// # 契約
/// - 拒む: 形式でないポインタなら扱わない使い方
/// - 後: 受ける値なら据えて S_OK、他は何も変えずに E_INVALIDARG @test(tests::a_choice_is_set_and_read_back) @test(sake::guests dwformat::the_default_host_matches_windows)
fn choose(table: &mut dyn Table, this: ComObject, value: u32, choice: Choice) -> Result<Answer, Halt> {
    let format = table.format_mut(this).ok_or_else(not_object)?;
    Ok(Answer::new(if format.choices.set(choice, value) { S_OK } else { E_INVALIDARG }))
}

/// 性質 `choice` の値。
///
/// # 契約
/// - 拒む: 形式でないポインタなら扱わない使い方
/// - 後: 今の値 @test(tests::a_choice_is_set_and_read_back) @test(sake::guests dwformat::the_default_host_matches_windows)
fn chosen(table: &dyn Table, this: ComObject, choice: Choice) -> Result<Answer, Halt> {
    Ok(Answer::new(table.format(this).ok_or_else(not_object)?.choices.get(choice)))
}

/// IDWriteTextFormat::SetTextAlignment。
///
/// # Errors
/// 形式でないポインタ。
///
/// # 契約
/// - 後: 受ける値なら行の中の揃えを据えて S_OK、他は E_INVALIDARG @test(tests::a_choice_is_set_and_read_back) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn set_text_alignment(table: Formats<'_>, (this, value): (ComObject, EnumNumber)) -> Result<Answer, Halt> {
    choose(table.0, this, value.0, Choice::Text)
}

/// IDWriteTextFormat::GetTextAlignment。
///
/// # Errors
/// 形式でないポインタ。
///
/// # 契約
/// - 後: 行の中の揃え @test(tests::a_choice_is_set_and_read_back) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn get_text_alignment(table: Formats<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    chosen(table.0, this, Choice::Text)
}

/// IDWriteTextFormat::SetParagraphAlignment。
///
/// # Errors
/// 形式でないポインタ。
///
/// # 契約
/// - 後: 受ける値なら段落の揃えを据えて S_OK、他は E_INVALIDARG @test(tests::a_choice_is_set_and_read_back) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn set_paragraph_alignment(table: Formats<'_>, (this, value): (ComObject, EnumNumber)) -> Result<Answer, Halt> {
    choose(table.0, this, value.0, Choice::Paragraph)
}

/// IDWriteTextFormat::GetParagraphAlignment。
///
/// # Errors
/// 形式でないポインタ。
///
/// # 契約
/// - 後: 段落の揃え @test(tests::a_choice_is_set_and_read_back) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn get_paragraph_alignment(table: Formats<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    chosen(table.0, this, Choice::Paragraph)
}

/// IDWriteTextFormat::SetWordWrapping。
///
/// # Errors
/// 形式でないポインタ。
///
/// # 契約
/// - 後: 受ける値なら折り返しを据えて S_OK、他は E_INVALIDARG @test(tests::a_choice_is_set_and_read_back) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn set_word_wrapping(table: Formats<'_>, (this, value): (ComObject, EnumNumber)) -> Result<Answer, Halt> {
    choose(table.0, this, value.0, Choice::Wrapping)
}

/// IDWriteTextFormat::GetWordWrapping。
///
/// # Errors
/// 形式でないポインタ。
///
/// # 契約
/// - 後: 折り返し @test(tests::a_choice_is_set_and_read_back) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn get_word_wrapping(table: Formats<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    chosen(table.0, this, Choice::Wrapping)
}

/// IDWriteTextFormat::SetReadingDirection。
///
/// # Errors
/// 形式でないポインタ。
///
/// # 契約
/// - 後: 受ける値なら読む向きを据えて S_OK、他は E_INVALIDARG @test(tests::a_choice_is_set_and_read_back) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn set_reading_direction(table: Formats<'_>, (this, value): (ComObject, EnumNumber)) -> Result<Answer, Halt> {
    choose(table.0, this, value.0, Choice::Reading)
}

/// IDWriteTextFormat::GetReadingDirection。
///
/// # Errors
/// 形式でないポインタ。
///
/// # 契約
/// - 後: 読む向き @test(tests::a_choice_is_set_and_read_back) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn get_reading_direction(table: Formats<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    chosen(table.0, this, Choice::Reading)
}

/// IDWriteTextFormat::SetFlowDirection。
///
/// # Errors
/// 形式でないポインタ。
///
/// # 契約
/// - 後: 受ける値なら行の進む向きを据えて S_OK、他は E_INVALIDARG @test(tests::a_choice_is_set_and_read_back) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn set_flow_direction(table: Formats<'_>, (this, value): (ComObject, EnumNumber)) -> Result<Answer, Halt> {
    choose(table.0, this, value.0, Choice::Flow)
}

/// IDWriteTextFormat::GetFlowDirection。
///
/// # Errors
/// 形式でないポインタ。
///
/// # 契約
/// - 後: 行の進む向き @test(tests::a_choice_is_set_and_read_back) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn get_flow_direction(table: Formats<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    chosen(table.0, this, Choice::Flow)
}

/// IDWriteTextFormat::SetVerticalGlyphOrientation。
///
/// # Errors
/// 形式でないポインタ。
///
/// # 契約
/// - 後: 受ける値なら縦書きの字の向きを据えて S_OK、他は E_INVALIDARG @test(tests::a_choice_is_set_and_read_back) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn set_vertical_glyph_orientation(table: Formats<'_>, (this, value): (ComObject, EnumNumber)) -> Result<Answer, Halt> {
    choose(table.0, this, value.0, Choice::Vertical)
}

/// IDWriteTextFormat::GetVerticalGlyphOrientation。
///
/// # Errors
/// 形式でないポインタ。
///
/// # 契約
/// - 後: 縦書きの字の向き @test(tests::a_choice_is_set_and_read_back) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn get_vertical_glyph_orientation(table: Formats<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    chosen(table.0, this, Choice::Vertical)
}

/// IDWriteTextFormat::SetLastLineWrapping。
///
/// # Errors
/// 形式でないポインタ。
///
/// # 契約
/// - 後: 受ける値なら最後の行を折り返すかを据えて S_OK、他は E_INVALIDARG @test(tests::a_choice_is_set_and_read_back) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn set_last_line_wrapping(table: Formats<'_>, (this, value): (ComObject, Bool32)) -> Result<Answer, Halt> {
    choose(table.0, this, value.0, Choice::LastLine)
}

/// IDWriteTextFormat::GetLastLineWrapping。
///
/// # Errors
/// 形式でないポインタ。
///
/// # 契約
/// - 後: 最後の行を折り返すか @test(tests::a_choice_is_set_and_read_back) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn get_last_line_wrapping(table: Formats<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    chosen(table.0, this, Choice::LastLine)
}

/// IDWriteTextFormat::SetOpticalAlignment。
///
/// # Errors
/// 形式でないポインタ。
///
/// # 契約
/// - 後: 受ける値なら光学的な揃えを据えて S_OK、他は E_INVALIDARG @test(tests::a_choice_is_set_and_read_back) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn set_optical_alignment(table: Formats<'_>, (this, value): (ComObject, EnumNumber)) -> Result<Answer, Halt> {
    choose(table.0, this, value.0, Choice::Optical)
}

/// IDWriteTextFormat::GetOpticalAlignment。
///
/// # Errors
/// 形式でないポインタ。
///
/// # 契約
/// - 後: 光学的な揃え @test(tests::a_choice_is_set_and_read_back) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn get_optical_alignment(table: Formats<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    chosen(table.0, this, Choice::Optical)
}

/// IDWriteTextFormat::SetAutomaticFontAxes。
///
/// # Errors
/// 形式でないポインタ。
///
/// # 契約
/// - 後: 受ける値なら自動で決める軸を据えて S_OK、他は E_INVALIDARG @test(tests::a_choice_is_set_and_read_back) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn set_automatic_font_axes(table: Formats<'_>, (this, value): (ComObject, Bool32)) -> Result<Answer, Halt> {
    choose(table.0, this, value.0, Choice::Axes)
}

/// IDWriteTextFormat::GetAutomaticFontAxes。
///
/// # Errors
/// 形式でないポインタ。
///
/// # 契約
/// - 後: 自動で決める軸 @test(tests::a_choice_is_set_and_read_back) @test(sake::guests dwformat::the_default_host_matches_windows)
pub fn get_automatic_font_axes(table: Formats<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    chosen(table.0, this, Choice::Axes)
}
