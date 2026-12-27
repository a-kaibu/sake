//! 線形グラデーションの筆の設定と変換を替える。

use super::*;

/// `GdipSetLineColors(筆, 始めの色, 終わりの色)`。
///
/// # 契約
/// - 拒む: [`change_kind`] の拒むもの
/// - 後: [`change_kind`] の答えで、二つの色を替える @test(sake::guests gdipline::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Color, Color)) -> Result<Reply, End>)]
pub(super) fn set_line_colors(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, first, last): (GpBrush, Color, Color)) -> Result<Reply, End> {
    change_kind(ctx, "GdipSetLineColors", brush.0, |line: &mut Line| {
        line.colors = [first.0, last.0];
        Ok(())
    })
}

/// `GdipSetLineGammaCorrection(筆, BOOL)`。
///
/// # 契約
/// - 拒む: [`change_kind`] の拒むもの
/// - 後: [`change_kind`] の答えで、ガンマの直しを替える @test(sake::guests gdipline::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Bool32)) -> Result<Reply, End>)]
pub(super) fn set_line_gamma_correction(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, gamma): (GpBrush, Bool32)) -> Result<Reply, End> {
    change_kind(ctx, "GdipSetLineGammaCorrection", brush.0, |line: &mut Line| {
        line.gamma = gamma.0;
        Ok(())
    })
}

/// `GdipSetLineWrapMode(筆, 塗り方)`。
///
/// # 契約
/// - 拒む: [`change_kind`] の拒むもの
/// - 後: [`change_kind`] の答えで、塗り方を [`Line::rewrap`] で替える @test(sake::guests gdipline::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn set_line_wrap_mode(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, wrap): (GpBrush, EnumNumber)) -> Result<Reply, End> {
    change_kind(ctx, "GdipSetLineWrapMode", brush.0, |line: &mut Line| line.rewrap(wrap.0))
}

/// `GdipSetLineLinearBlend(筆, 頂の場所, 高さ)`。
///
/// # 契約
/// - 拒む: [`reshape_blend`] の拒むもの
/// - 後: [`reshape_blend`] の答えで、混ぜ方を [`Blend::triangle`] に替える @test(sake::guests gdipblend::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Real, Real)) -> Result<Reply, End>)]
pub(super) fn set_line_linear_blend(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, focus, scale): (GpBrush, Real, Real)) -> Result<Reply, End> {
    reshape_blend::<Line>(ctx, "GdipSetLineLinearBlend", brush.0, Blend::triangle(focus, scale))
}

/// `GdipSetLineSigmaBlend(筆, 頂の場所, 高さ)`。
///
/// # 契約
/// - 拒む: [`reshape_blend`] の拒むもの
/// - 後: [`reshape_blend`] の答えで、混ぜ方を [`Blend::sigma`] に替える @test(sake::guests gdipblend::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Real, Real)) -> Result<Reply, End>)]
pub(super) fn set_line_sigma_blend(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, focus, scale): (GpBrush, Real, Real)) -> Result<Reply, End> {
    reshape_blend::<Line>(ctx, "GdipSetLineSigmaBlend", brush.0, Blend::sigma(focus, scale))
}

/// `GdipResetLineTransform(筆)`。
///
/// # 契約
/// - 拒む: [`straighten_brush`] の拒むもの
/// - 後: [`straighten_brush`] の答え @test(sake::guests gdipline::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush,)) -> Result<Reply, End>)]
pub(super) fn reset_line_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush,): (GpBrush,)) -> Result<Reply, End> {
    straighten_brush::<Line>(ctx, "GdipResetLineTransform", brush.0)
}

/// `GdipTranslateLineTransform(筆, x, y, 順)`。
///
/// # 契約
/// - 拒む: [`turn_brush`] の拒むもの
/// - 後: [`turn_brush`] の答えで、移動を掛ける @test(sake::guests gdipline::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Real, Real, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn translate_line_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, x, y, order): (GpBrush, Real, Real, EnumNumber)) -> Result<Reply, End> {
    turn_brush::<Line, _>(ctx, "GdipTranslateLineTransform", (brush.0, order.0), |matrix, order| matrix.translated(x, y, order))
}

/// `GdipScaleLineTransform(筆, x, y, 順)`。
///
/// # 契約
/// - 拒む: [`turn_brush`] の拒むもの
/// - 後: [`turn_brush`] の答えで、倍率を掛ける @test(sake::guests gdipline::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Real, Real, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn scale_line_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, x, y, order): (GpBrush, Real, Real, EnumNumber)) -> Result<Reply, End> {
    turn_brush::<Line, _>(ctx, "GdipScaleLineTransform", (brush.0, order.0), |matrix, order| matrix.scaled(x, y, order))
}

/// `GdipRotateLineTransform(筆, 角, 順)`。
///
/// # 契約
/// - 拒む: [`turn_brush`] の拒むもの
/// - 後: [`turn_brush`] の答えで、回転を掛ける @test(sake::guests gdipline::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Real, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn rotate_line_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, angle, order): (GpBrush, Real, EnumNumber)) -> Result<Reply, End> {
    turn_brush::<Line, _>(ctx, "GdipRotateLineTransform", (brush.0, order.0), |matrix, order| matrix.rotated(angle, order))
}

/// `GdipSetLineBlend(筆, 係数, 位置, 数)`。
///
/// # 契約
/// - 拒む: [`replace_blend`] の拒むもの
/// - 後: 位置が NULL なら InvalidParameter、他は [`replace_blend`] の答えで、混ぜ方を [`Blend::of_factor_words`] に替える @test(sake::guests gdipblend::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 並びを読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn set_line_blend(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, values, places, count): (GpBrush, Va, Va, DataLength)) -> Result<Reply, End> {
    if places.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    replace_blend::<Line, _>(ctx, "GdipSetLineBlend", (brush, values, places, count), Blend::of_factor_words)
}

/// `GdipSetLinePresetBlend(筆, 色, 位置, 数)`。
///
/// # 契約
/// - 拒む: [`replace_blend`] の拒むもの
/// - 後: 位置が NULL なら InvalidParameter、他は [`replace_blend`] の答えで、混ぜ方を [`Blend::of_colors`] に替える @test(sake::guests gdipblend::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 並びを読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn set_line_preset_blend(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, values, places, count): (GpBrush, Va, Va, DataLength)) -> Result<Reply, End> {
    if places.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    replace_blend::<Line, _>(ctx, "GdipSetLinePresetBlend", (brush, values, places, count), Blend::of_colors)
}

/// `GdipSetLineTransform(筆, 行列)`。
///
/// # 契約
/// - 拒む: [`set_turn`] の拒むもの
/// - 後: [`set_turn`] の答えで、筆の行列を渡された行列に替える @test(sake::guests gdipline::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, GpMatrix)) -> Result<Reply, End>)]
pub(super) fn set_line_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, handles: (GpBrush, GpMatrix)) -> Result<Reply, End> {
    set_turn::<Line, _>(ctx, "GdipSetLineTransform", handles, |_, by| *by)
}

/// `GdipMultiplyLineTransform(筆, 行列, 順)`。
///
/// # 契約
/// - 拒む: [`multiply_turn`] の拒むもの
/// - 後: [`multiply_turn`] の答え @test(sake::guests gdipline::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, GpMatrix, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn multiply_line_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, args: (GpBrush, GpMatrix, EnumNumber)) -> Result<Reply, End> {
    multiply_turn::<Line>(ctx, "GdipMultiplyLineTransform", args)
}
