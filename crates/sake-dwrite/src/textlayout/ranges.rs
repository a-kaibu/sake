//! IDWriteTextLayout の、範囲の太さ・斜め・幅・大きさ・下線・取り消し線の方法。

use super::super::{Dwrite, real};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::{Bool32, ComObject, DataLength, EnumNumber, Index, SingleBits};
use sake::win::ctx::Ctx;
use super::{styled, style_given};

/// IDWriteTextLayout::SetFontWeight。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`
/// - 後: 1 から 999 の太さを範囲に据えて S_OK、他は [`styled`] の答え @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`styled`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, EnumNumber, Index, DataLength)) -> Result<Reply, End>)]
pub(crate) fn set_range_font_weight(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value, first, length): (ComObject, EnumNumber, Index, DataLength)) -> Result<Reply, End> {
    styled(ctx, "IDWriteTextLayout::SetFontWeight", this.0, [first.0, length.0], (1..=999).contains(&value.0), |style| style.weight = value.0)
}

/// IDWriteTextLayout::GetFontWeight。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`。書けない出力先は access violation
/// - 後: 位置の太さと、書式の同じ範囲 @test(sake::guests dwrange::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Index, Va, Va)) -> Result<Reply, End>)]
pub(crate) fn get_range_font_weight(ctx: &mut Ctx<'_, '_, Dwrite>, (this, position, out, range): (ComObject, Index, Va, Va)) -> Result<Reply, End> {
    style_given(ctx, "IDWriteTextLayout::GetFontWeight", (this.0, position.0), (&[out], range), |style| vec![style.weight])
}

/// IDWriteTextLayout::SetFontStyle。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`
/// - 後: 0 から 2 の傾きを範囲に据えて S_OK、他は [`styled`] の答え @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`styled`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, EnumNumber, Index, DataLength)) -> Result<Reply, End>)]
pub(crate) fn set_range_font_style(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value, first, length): (ComObject, EnumNumber, Index, DataLength)) -> Result<Reply, End> {
    styled(ctx, "IDWriteTextLayout::SetFontStyle", this.0, [first.0, length.0], value.0 <= 2, |style| style.slant = value.0)
}

/// IDWriteTextLayout::GetFontStyle。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`。書けない出力先は access violation
/// - 後: 位置の傾きと、書式の同じ範囲 @test(sake::guests dwrange::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Index, Va, Va)) -> Result<Reply, End>)]
pub(crate) fn get_range_font_style(ctx: &mut Ctx<'_, '_, Dwrite>, (this, position, out, range): (ComObject, Index, Va, Va)) -> Result<Reply, End> {
    style_given(ctx, "IDWriteTextLayout::GetFontStyle", (this.0, position.0), (&[out], range), |style| vec![style.slant])
}

/// IDWriteTextLayout::SetFontStretch。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`
/// - 後: 1 から 9 の幅を範囲に据えて S_OK、他は [`styled`] の答え @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`styled`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, EnumNumber, Index, DataLength)) -> Result<Reply, End>)]
pub(crate) fn set_range_font_stretch(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value, first, length): (ComObject, EnumNumber, Index, DataLength)) -> Result<Reply, End> {
    styled(ctx, "IDWriteTextLayout::SetFontStretch", this.0, [first.0, length.0], (1..=9).contains(&value.0), |style| style.stretch = value.0)
}

/// IDWriteTextLayout::GetFontStretch。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`。書けない出力先は access violation
/// - 後: 位置の幅と、書式の同じ範囲 @test(sake::guests dwrange::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Index, Va, Va)) -> Result<Reply, End>)]
pub(crate) fn get_range_font_stretch(ctx: &mut Ctx<'_, '_, Dwrite>, (this, position, out, range): (ComObject, Index, Va, Va)) -> Result<Reply, End> {
    style_given(ctx, "IDWriteTextLayout::GetFontStretch", (this.0, position.0), (&[out], range), |style| vec![style.stretch])
}

/// IDWriteTextLayout::SetFontSize。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`
/// - 後: 0 より大きい大きさを範囲に据えて S_OK、他は [`styled`] の答え @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`styled`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, SingleBits, Index, DataLength)) -> Result<Reply, End>)]
pub(crate) fn set_range_font_size(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value, first, length): (ComObject, SingleBits, Index, DataLength)) -> Result<Reply, End> {
    styled(ctx, "IDWriteTextLayout::SetFontSize", this.0, [first.0, length.0], real::positive(value.0), |style| style.size = f32::from_bits(value.0))
}

/// IDWriteTextLayout::GetFontSize。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`。書けない出力先は access violation
/// - 後: 位置の大きさと、書式の同じ範囲 @test(sake::guests dwrange::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Index, Va, Va)) -> Result<Reply, End>)]
pub(crate) fn get_range_font_size(ctx: &mut Ctx<'_, '_, Dwrite>, (this, position, out, range): (ComObject, Index, Va, Va)) -> Result<Reply, End> {
    style_given(ctx, "IDWriteTextLayout::GetFontSize", (this.0, position.0), (&[out], range), |style| vec![style.size.to_bits()])
}

/// IDWriteTextLayout::SetUnderline。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`
/// - 後: どの値の下線 (0 でなければ 1)を範囲に据えて S_OK、他は [`styled`] の答え @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`styled`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Bool32, Index, DataLength)) -> Result<Reply, End>)]
pub(crate) fn set_range_underline(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value, first, length): (ComObject, Bool32, Index, DataLength)) -> Result<Reply, End> {
    styled(ctx, "IDWriteTextLayout::SetUnderline", this.0, [first.0, length.0], true, |style| style.underline = value.0 != 0)
}

/// IDWriteTextLayout::GetUnderline。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`。書けない出力先は access violation
/// - 後: 位置の下線と、書式の同じ範囲 @test(sake::guests dwrange::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Index, Va, Va)) -> Result<Reply, End>)]
pub(crate) fn get_range_underline(ctx: &mut Ctx<'_, '_, Dwrite>, (this, position, out, range): (ComObject, Index, Va, Va)) -> Result<Reply, End> {
    style_given(ctx, "IDWriteTextLayout::GetUnderline", (this.0, position.0), (&[out], range), |style| vec![u32::from(style.underline)])
}

/// IDWriteTextLayout::SetStrikethrough。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`
/// - 後: どの値の取り消し線 (0 でなければ 1)を範囲に据えて S_OK、他は [`styled`] の答え @test(sake::guests dwrange::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`styled`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Bool32, Index, DataLength)) -> Result<Reply, End>)]
pub(crate) fn set_range_strikethrough(ctx: &mut Ctx<'_, '_, Dwrite>, (this, value, first, length): (ComObject, Bool32, Index, DataLength)) -> Result<Reply, End> {
    styled(ctx, "IDWriteTextLayout::SetStrikethrough", this.0, [first.0, length.0], true, |style| style.strike = value.0 != 0)
}

/// IDWriteTextLayout::GetStrikethrough。
///
/// # 契約
/// - 拒む: レイアウトでないポインタなら `End`。書けない出力先は access violation
/// - 後: 位置の取り消し線と、書式の同じ範囲 @test(sake::guests dwrange::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Index, Va, Va)) -> Result<Reply, End>)]
pub(crate) fn get_range_strikethrough(ctx: &mut Ctx<'_, '_, Dwrite>, (this, position, out, range): (ComObject, Index, Va, Va)) -> Result<Reply, End> {
    style_given(ctx, "IDWriteTextLayout::GetStrikethrough", (this.0, position.0), (&[out], range), |style| vec![u32::from(style.strike)])
}
