//! IDWriteTextFormat の、数と真偽で据える性質 (揃え、折り返し、向き、タブの幅) を据える・読む方法。

use super::{choose, chosen, format, format_mut, taken};
use super::super::format::{Choice, Shown};
use super::super::{Dwrite, real};
use sake::end::End;
use sake::win::Reply;
use sake::win::args::{Bool32, ComObject, EnumNumber, SingleBits};
use sake::win::ctx::Ctx;

/// IDWriteTextFormat::SetTextAlignment。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 受ける値なら行の中の揃えを据えて S_OK、他は E_INVALIDARG @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, EnumNumber)) -> Result<Reply, End>)]
pub(crate) fn set_text_alignment(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value): (ComObject, EnumNumber)) -> Result<Reply, End> {
    choose(ctx, "IDWriteTextFormat::SetTextAlignment", (this.0, value.0), Choice::Text)
}

/// IDWriteTextFormat::GetTextAlignment。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 行の中の揃え @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn get_text_alignment(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    chosen(ctx, "IDWriteTextFormat::GetTextAlignment", this.0, Choice::Text)
}

/// IDWriteTextFormat::SetParagraphAlignment。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 受ける値なら段落の揃えを据えて S_OK、他は E_INVALIDARG @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, EnumNumber)) -> Result<Reply, End>)]
pub(crate) fn set_paragraph_alignment(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value): (ComObject, EnumNumber)) -> Result<Reply, End> {
    choose(ctx, "IDWriteTextFormat::SetParagraphAlignment", (this.0, value.0), Choice::Paragraph)
}

/// IDWriteTextFormat::GetParagraphAlignment。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 段落の揃え @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn get_paragraph_alignment(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    chosen(ctx, "IDWriteTextFormat::GetParagraphAlignment", this.0, Choice::Paragraph)
}

/// IDWriteTextFormat::SetWordWrapping。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 受ける値なら折り返しを据えて S_OK、他は E_INVALIDARG @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, EnumNumber)) -> Result<Reply, End>)]
pub(crate) fn set_word_wrapping(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value): (ComObject, EnumNumber)) -> Result<Reply, End> {
    choose(ctx, "IDWriteTextFormat::SetWordWrapping", (this.0, value.0), Choice::Wrapping)
}

/// IDWriteTextFormat::GetWordWrapping。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 折り返し @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn get_word_wrapping(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    chosen(ctx, "IDWriteTextFormat::GetWordWrapping", this.0, Choice::Wrapping)
}

/// IDWriteTextFormat::SetReadingDirection。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 受ける値なら読む向きを据えて S_OK、他は E_INVALIDARG @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, EnumNumber)) -> Result<Reply, End>)]
pub(crate) fn set_reading_direction(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value): (ComObject, EnumNumber)) -> Result<Reply, End> {
    choose(ctx, "IDWriteTextFormat::SetReadingDirection", (this.0, value.0), Choice::Reading)
}

/// IDWriteTextFormat::GetReadingDirection。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 読む向き @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn get_reading_direction(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    chosen(ctx, "IDWriteTextFormat::GetReadingDirection", this.0, Choice::Reading)
}

/// IDWriteTextFormat::SetFlowDirection。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 受ける値なら行の進む向きを据えて S_OK、他は E_INVALIDARG @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, EnumNumber)) -> Result<Reply, End>)]
pub(crate) fn set_flow_direction(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value): (ComObject, EnumNumber)) -> Result<Reply, End> {
    choose(ctx, "IDWriteTextFormat::SetFlowDirection", (this.0, value.0), Choice::Flow)
}

/// IDWriteTextFormat::GetFlowDirection。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 行の進む向き @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn get_flow_direction(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    chosen(ctx, "IDWriteTextFormat::GetFlowDirection", this.0, Choice::Flow)
}

/// IDWriteTextFormat::SetVerticalGlyphOrientation。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 受ける値なら縦書きの字の向きを据えて S_OK、他は E_INVALIDARG @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, EnumNumber)) -> Result<Reply, End>)]
pub(crate) fn set_vertical_glyph_orientation(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value): (ComObject, EnumNumber)) -> Result<Reply, End> {
    choose(ctx, "IDWriteTextFormat::SetVerticalGlyphOrientation", (this.0, value.0), Choice::Vertical)
}

/// IDWriteTextFormat::GetVerticalGlyphOrientation。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 縦書きの字の向き @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn get_vertical_glyph_orientation(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    chosen(ctx, "IDWriteTextFormat::GetVerticalGlyphOrientation", this.0, Choice::Vertical)
}

/// IDWriteTextFormat::SetLastLineWrapping。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 受ける値なら最後の行を折り返すかを据えて S_OK、他は E_INVALIDARG @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Bool32)) -> Result<Reply, End>)]
pub(crate) fn set_last_line_wrapping(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value): (ComObject, Bool32)) -> Result<Reply, End> {
    choose(ctx, "IDWriteTextFormat::SetLastLineWrapping", (this.0, value.0), Choice::LastLine)
}

/// IDWriteTextFormat::GetLastLineWrapping。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 最後の行を折り返すか @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn get_last_line_wrapping(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    chosen(ctx, "IDWriteTextFormat::GetLastLineWrapping", this.0, Choice::LastLine)
}

/// IDWriteTextFormat::SetOpticalAlignment。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 受ける値なら光学的な揃えを据えて S_OK、他は E_INVALIDARG @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, EnumNumber)) -> Result<Reply, End>)]
pub(crate) fn set_optical_alignment(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value): (ComObject, EnumNumber)) -> Result<Reply, End> {
    choose(ctx, "IDWriteTextFormat::SetOpticalAlignment", (this.0, value.0), Choice::Optical)
}

/// IDWriteTextFormat::GetOpticalAlignment。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 光学的な揃え @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn get_optical_alignment(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    chosen(ctx, "IDWriteTextFormat::GetOpticalAlignment", this.0, Choice::Optical)
}

/// IDWriteTextFormat::SetAutomaticFontAxes。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 受ける値なら自動で決める軸を据えて S_OK、他は E_INVALIDARG @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Bool32)) -> Result<Reply, End>)]
pub(crate) fn set_automatic_font_axes(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value): (ComObject, Bool32)) -> Result<Reply, End> {
    choose(ctx, "IDWriteTextFormat::SetAutomaticFontAxes", (this.0, value.0), Choice::Axes)
}

/// IDWriteTextFormat::GetAutomaticFontAxes。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 自動で決める軸 @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn get_automatic_font_axes(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    chosen(ctx, "IDWriteTextFormat::GetAutomaticFontAxes", this.0, Choice::Axes)
}

/// IDWriteTextFormat::SetIncrementalTabStop。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: 0 より大きければタブの幅を据えて S_OK、他は E_INVALIDARG @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, SingleBits)) -> Result<Reply, End>)]
pub(crate) fn set_incremental_tab_stop(ctx: &mut Ctx<'_, '_, Dwrite>, (this, width): (ComObject, SingleBits)) -> Result<Reply, End> {
    let format = format_mut(ctx, "IDWriteTextFormat::SetIncrementalTabStop", this.0)?;
    let accepted = real::positive(width.0);
    if accepted {
        format.tab = width.0;
    }
    Ok(taken(accepted))
}

/// IDWriteTextFormat::GetIncrementalTabStop。
///
/// # 契約
/// - 拒む: 形式でないポインタなら `End`
/// - 後: タブの幅 (小数) @test(sake::guests dwformat::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn get_incremental_tab_stop(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(format(ctx, "IDWriteTextFormat::GetIncrementalTabStop", this.0)?.shown(Shown::Tab))
}
