//! IDWriteTextLayout の、範囲の太さ・斜め・幅・大きさ・下線・取り消し線の方法。

use super::super::{Dwrite, real};
use sake::end::End;
use sake::win::Reply;
use sake::win::args::{Bool32, ComObject, EnumNumber, SingleBits};
use crate::range::TextRange;
use sake::win::ctx::Ctx;
use super::styled;

/// IDWriteTextLayout::SetFontWeight。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`
/// - 後: 1 から 999 の太さを範囲に据えて S_OK、他は [`styled`] の答え @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`styled`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, EnumNumber, TextRange)) -> Result<Reply, End>)]
pub(crate) fn set_range_font_weight(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value, range): (ComObject, EnumNumber, TextRange)) -> Result<Reply, End> {
    styled(ctx, "IDWriteTextLayout::SetFontWeight", this.0, range.words(), (1..=999).contains(&value.0), |style| style.weight = value.0)
}

/// IDWriteTextLayout::SetFontStyle。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`
/// - 後: 0 から 2 の傾きを範囲に据えて S_OK、他は [`styled`] の答え @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`styled`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, EnumNumber, TextRange)) -> Result<Reply, End>)]
pub(crate) fn set_range_font_style(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value, range): (ComObject, EnumNumber, TextRange)) -> Result<Reply, End> {
    styled(ctx, "IDWriteTextLayout::SetFontStyle", this.0, range.words(), value.0 <= 2, |style| style.slant = value.0)
}

/// IDWriteTextLayout::SetFontStretch。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`
/// - 後: 1 から 9 の幅を範囲に据えて S_OK、他は [`styled`] の答え @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`styled`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, EnumNumber, TextRange)) -> Result<Reply, End>)]
pub(crate) fn set_range_font_stretch(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value, range): (ComObject, EnumNumber, TextRange)) -> Result<Reply, End> {
    styled(ctx, "IDWriteTextLayout::SetFontStretch", this.0, range.words(), (1..=9).contains(&value.0), |style| style.stretch = value.0)
}

/// IDWriteTextLayout::SetFontSize。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`
/// - 後: 0 より大きい大きさを範囲に据えて S_OK、他は [`styled`] の答え @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`styled`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, SingleBits, TextRange)) -> Result<Reply, End>)]
pub(crate) fn set_range_font_size(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value, range): (ComObject, SingleBits, TextRange)) -> Result<Reply, End> {
    styled(ctx, "IDWriteTextLayout::SetFontSize", this.0, range.words(), real::positive(value.0), |style| style.size = f32::from_bits(value.0))
}

/// IDWriteTextLayout::SetUnderline。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`
/// - 後: どの値の下線 (0 でなければ 1)を範囲に据えて S_OK、他は [`styled`] の答え @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`styled`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Bool32, TextRange)) -> Result<Reply, End>)]
pub(crate) fn set_range_underline(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value, range): (ComObject, Bool32, TextRange)) -> Result<Reply, End> {
    styled(ctx, "IDWriteTextLayout::SetUnderline", this.0, range.words(), true, |style| style.underline = value.0 != 0)
}

/// IDWriteTextLayout::SetStrikethrough。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`
/// - 後: どの値の取り消し線 (0 でなければ 1)を範囲に据えて S_OK、他は [`styled`] の答え @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`styled`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Bool32, TextRange)) -> Result<Reply, End>)]
pub(crate) fn set_range_strikethrough(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value, range): (ComObject, Bool32, TextRange)) -> Result<Reply, End> {
    styled(ctx, "IDWriteTextLayout::SetStrikethrough", this.0, range.words(), true, |style| style.strike = value.0 != 0)
}
