//! 線形グラデーションの筆の設定を読む。

use super::*;

/// `GdipGetLineRect(筆, 四つの REAL の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_kind`] の拒むもの
/// - 後: [`tell_kind`] の答えで、長方形の x、y、幅、高さ @test(sake::guests gdipline::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
pub(super) fn get_line_rect(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_kind(ctx, "GdipGetLineRect", brush.0, out, |line: &Line| line.rect.map(Real::bits))
}

/// `GdipGetLineRectI(筆, 四つの INT の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_kind`] の拒むもの
/// - 後: [`tell_kind`] の答えで、長方形の x、y、幅、高さを [`Real::to_int`] で丸めた数 @test(sake::guests gdipline::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
pub(super) fn get_line_rect_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_kind(ctx, "GdipGetLineRectI", brush.0, out, |line: &Line| line.rect.map(Real::to_int))
}

/// `GdipGetLineColors(筆, 二つの色の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_kind`] の拒むもの
/// - 後: [`tell_kind`] の答えで、始めと終わりの色 (ARGB) @test(sake::guests gdipline::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
pub(super) fn get_line_colors(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_kind(ctx, "GdipGetLineColors", brush.0, out, |line: &Line| line.colors)
}

/// `GdipGetLineGammaCorrection(筆, BOOL の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_kind`] の拒むもの
/// - 後: [`tell_kind`] の答えで、渡された BOOL のまま @test(sake::guests gdipline::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
pub(super) fn get_line_gamma_correction(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_kind(ctx, "GdipGetLineGammaCorrection", brush.0, out, |line: &Line| [line.gamma])
}

/// `GdipGetLineWrapMode(筆, INT の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_kind`] の拒むもの
/// - 後: [`tell_kind`] の答えで、塗り方の番号 @test(sake::guests gdipline::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
pub(super) fn get_line_wrap_mode(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_kind(ctx, "GdipGetLineWrapMode", brush.0, out, |line: &Line| [line.wrap])
}

/// `GdipGetLineBlendCount(筆, INT の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_count`] の拒むもの
/// - 後: [`tell_count`] の答えで、係数の並びの数。色の並びを持つ筆ではその数 @test(sake::guests gdipblend::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
pub(super) fn get_line_blend_count(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_count::<Line>(ctx, "GdipGetLineBlendCount", (brush.0, out), Blend::count)
}

/// `GdipGetLinePresetBlendCount(筆, INT の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_count`] の拒むもの
/// - 後: [`tell_count`] の答えで、色の並びの数。持たなければ 0 @test(sake::guests gdipblend::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
pub(super) fn get_line_preset_blend_count(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_count::<Line>(ctx, "GdipGetLinePresetBlendCount", (brush.0, out), |blend| blend.colors().map(<[_]>::len).absent(Absent::Unset, 0))
}

/// `GdipGetLineBlend(筆, 係数の出力先, 位置の出力先, 数)`。
///
/// # 契約
/// - 拒む: [`give_blend`] の拒むもの
/// - 後: [`give_blend`] の答えで、[`Pairs::of_factors`] を書く @test(sake::guests gdipblend::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn get_line_blend(ctx: &mut Ctx<'_, '_, Gdiplus>, out: (GpBrush, Va, Va, DataLength)) -> Result<Reply, End> {
    give_blend::<Line>(ctx, "GdipGetLineBlend", out, Pairs::of_factors)
}

/// `GdipGetLinePresetBlend(筆, 色の出力先, 位置の出力先, 数)`。
///
/// # 契約
/// - 拒む: [`give_blend`] の拒むもの
/// - 後: [`give_blend`] の答えで、[`Pairs::of_colors`] を書く @test(sake::guests gdipblend::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn get_line_preset_blend(ctx: &mut Ctx<'_, '_, Gdiplus>, out: (GpBrush, Va, Va, DataLength)) -> Result<Reply, End> {
    give_blend::<Line>(ctx, "GdipGetLinePresetBlend", out, Pairs::of_colors)
}

/// `GdipGetLineTransform(筆, 行列)`。
///
/// # 契約
/// - 拒む: [`give_turn`] の拒むもの
/// - 後: [`give_turn`] の答え @test(sake::guests gdipline::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, GpMatrix)) -> Result<Reply, End>)]
pub(super) fn get_line_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, handles: (GpBrush, GpMatrix)) -> Result<Reply, End> {
    give_turn::<Line>(ctx, "GdipGetLineTransform", handles)
}
