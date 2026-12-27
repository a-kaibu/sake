//! パスのグラデーションの筆の設定を読む。

use super::*;

/// 筆の点の数を `out` へ書く。
///
/// # 契約
/// - 拒む: [`objects::tell`] の拒むもの、他の種類の筆なら `AnotherBrush`、数が 32 ビットに入らなければ `ManyPoints`
/// - 後: 筆か `out` が NULL なら InvalidParameter、他は点の数を書いて Ok。書けなければ access violation @test(sake::guests gdippgrad::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (u32, Va)) -> Result<Reply, End>)]
pub(super) fn tell_points(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (brush, out): (u32, Va)) -> Result<Reply, End> {
    objects::tell(ctx, api, brush, out, |brush: &Brush| match PathGradient::part(brush) {
        Some(part) => u32::try_from(part.surround.len()).map_err(|_| unsupported(api, GdiplusCase::ManyPoints)),
        None => Err(unsupported(api, GdiplusCase::AnotherBrush)),
    })
}

/// `GdipGetPathGradientBlend(筆, 係数の出力先, 位置の出力先, 数)`。
///
/// # 契約
/// - 拒む: [`give_blend`] の拒むもの
/// - 後: [`give_blend`] の答えで、[`Pairs::of_factors`] を書く @test(sake::guests gdippgblend::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn gdip_get_path_gradient_blend(ctx: &mut Ctx<'_, '_, Gdiplus>, out: (GpBrush, Va, Va, DataLength)) -> Result<Reply, End> {
    give_blend::<PathGradient>(ctx, "GdipGetPathGradientBlend", out, Pairs::of_factors)
}

/// `GdipGetPathGradientBlendCount(筆, INT の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_count`] の拒むもの
/// - 後: [`tell_count`] の答えで、係数の並びの数。色の並びを持つ筆ではその数 @test(sake::guests gdippgblend::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
pub(super) fn gdip_get_path_gradient_blend_count(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_count::<PathGradient>(ctx, "GdipGetPathGradientBlendCount", (brush.0, out), Blend::count)
}

/// `GdipGetPathGradientCenterColor(筆, ARGB の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_kind`] の拒むもの
/// - 後: [`tell_kind`] の答えで、中心の色 @test(sake::guests gdippgrad::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
pub(super) fn gdip_get_path_gradient_center_color(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_kind(ctx, "GdipGetPathGradientCenterColor", brush.0, out, |part: &PathGradient| [part.color])
}

/// `GdipGetPathGradientCenterPoint(筆, 点の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_kind`] の拒むもの
/// - 後: [`tell_kind`] の答えで、中心の点 @test(sake::guests gdippgrad::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
pub(super) fn gdip_get_path_gradient_center_point(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_kind(ctx, "GdipGetPathGradientCenterPoint", brush.0, out, |part: &PathGradient| [part.center.x.bits(), part.center.y.bits()])
}

/// `GdipGetPathGradientCenterPointI(筆, 整数の点の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_kind`] の拒むもの
/// - 後: [`tell_kind`] の答えで、中心の点に 0.5 を足して負の無限大の方向へ丸めた整数 @test(sake::guests gdippgrad::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
pub(super) fn gdip_get_path_gradient_center_point_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_kind(ctx, "GdipGetPathGradientCenterPointI", brush.0, out, |part: &PathGradient| [part.center.x.to_int(), part.center.y.to_int()])
}

/// `GdipGetPathGradientFocusScales(筆, 横の倍率の出力先, 縦の倍率の出力先)`。
///
/// # 契約
/// - 拒む: [`held_kind`] の拒むもの、kome の失敗なら `End`
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は渡された倍率のまま書いて Ok。書けなければ access violation @test(sake::guests gdippgrad::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va, Va)) -> Result<Reply, End>)]
pub(super) fn gdip_get_path_gradient_focus_scales(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, across, down): (GpBrush, Va, Va)) -> Result<Reply, End> {
    if across.get() == 0 || down.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let part = match held_kind::<PathGradient>(ctx, "GdipGetPathGradientFocusScales", brush.0)? {
        Ok(part) => part,
        Err(status) => return Ok(status.reply()),
    };
    let written = abi::batch(ctx.process(), ctx.env(), |memory| {
        memory.write_u32(across, part.focus[0].bits())?;
        memory.write_u32(down, part.focus[1].bits())
    })?;
    Ok(Reply::after(ctx.or_raise(written), Status::Ok.reply()))
}

/// `GdipGetPathGradientGammaCorrection(筆, BOOL の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_kind`] の拒むもの
/// - 後: [`tell_kind`] の答えで、渡された BOOL のまま @test(sake::guests gdippgrad::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
pub(super) fn gdip_get_path_gradient_gamma_correct_ion(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_kind(ctx, "GdipGetPathGradientGammaCorrection", brush.0, out, |part: &PathGradient| [part.gamma])
}

/// `GdipGetPathGradientPath(筆, 道)`。
///
/// # 契約
/// - 後: 起きていなくても、引数が NULL でも、どこにも触れずに NotImplemented (Windows の答え) @test(sake::guests gdippgrad::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, GpPath)) -> Result<Reply, End>)]
pub(super) fn gdip_get_path_gradient_path(_ctx: &mut Ctx<'_, '_, Gdiplus>, (_, _): (GpBrush, GpPath)) -> Result<Reply, End> {
    Ok(Status::NotImplemented.reply())
}

/// `GdipGetPathGradientPointCount(筆, INT の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_points`] の拒むもの
/// - 後: [`tell_points`] の答え @test(sake::guests gdippgrad::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
pub(super) fn gdip_get_path_gradient_point_count(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_points(ctx, "GdipGetPathGradientPointCount", (brush.0, out))
}

/// `GdipGetPathGradientPresetBlend(筆, 色の出力先, 位置の出力先, 数)`。
///
/// # 契約
/// - 拒む: [`give_blend`] の拒むもの
/// - 後: 筆も色の出力先も NULL でなく、数が負なら OutOfMemory、他は [`give_blend`] の答えで、[`Pairs::of_last_colors`] を書く @test(sake::guests gdippgblend::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn gdip_get_path_gradient_preset_blend(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, colors, places, count): (GpBrush, Va, Va, DataLength)) -> Result<Reply, End> {
    if brush.0 != 0 && colors.get() != 0 && count.0.cast_signed() < 0 {
        return Ok(Status::OutOfMemory.reply());
    }
    give_blend::<PathGradient>(ctx, "GdipGetPathGradientPresetBlend", (brush, colors, places, count), Pairs::of_last_colors)
}

/// `GdipGetPathGradientPresetBlendCount(筆, INT の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_count`] の拒むもの
/// - 後: [`tell_count`] の答えで、色の並びの数。持たなければ 0 @test(sake::guests gdippgblend::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
pub(super) fn gdip_get_path_gradient_preset_blend_count(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_count::<PathGradient>(ctx, "GdipGetPathGradientPresetBlendCount", (brush.0, out), |blend| blend.colors().map(<[_]>::len).absent(Absent::Unset, 0))
}

/// `GdipGetPathGradientRect(筆, 長方形の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_kind`] の拒むもの
/// - 後: [`tell_kind`] の答えで、点を囲む長方形 @test(sake::guests gdippgrad::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
pub(super) fn gdip_get_path_gradient_rect(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_kind(ctx, "GdipGetPathGradientRect", brush.0, out, |part: &PathGradient| part.rect.map(Real::bits))
}

/// `GdipGetPathGradientRectI(筆, 整数の長方形の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_kind`] の拒むもの
/// - 後: [`tell_kind`] の答えで、点を囲む長方形の値に 0.5 を足して負の無限大の方向へ丸めた整数 @test(sake::guests gdippgrad::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
pub(super) fn gdip_get_path_gradient_rect_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_kind(ctx, "GdipGetPathGradientRectI", brush.0, out, |part: &PathGradient| part.rect.map(Real::to_int))
}

/// `GdipGetPathGradientSurroundColorCount(筆, INT の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_points`] の拒むもの
/// - 後: [`tell_points`] の答え。囲む色をいくつ渡しても点の数 @test(sake::guests gdippgrad::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
pub(super) fn gdip_get_path_gradient_surround_color_count(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_points(ctx, "GdipGetPathGradientSurroundColorCount", (brush.0, out))
}

/// `GdipGetPathGradientSurroundColorsWithCount(筆, ARGB の並びの出力先, 数の入出力)`。
///
/// # 契約
/// - 拒む: [`held_kind`] の拒むもの、kome の失敗なら `End`
/// - 後: 筆か色の出力先が NULL なら InvalidParameter、数が点の数より少なければ InvalidParameter でどこにも触れない。他は点ごとの色を書き、数を [`PathGradient::told_colors`] に替えて Ok。読み書きできなければ (数が NULL でも) access violation @test(sake::guests gdippgrad::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va, Va)) -> Result<Reply, End>)]
pub(super) fn gdip_get_path_gradient_surround_colors_with_count(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, colors, count): (GpBrush, Va, Va)) -> Result<Reply, End> {
    if colors.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let part = match held_kind::<PathGradient>(ctx, "GdipGetPathGradientSurroundColorsWithCount", brush.0)? {
        Ok(part) => part,
        Err(status) => return Ok(status.reply()),
    };
    let room = match ctx.read_or_raise::<u32>(count)? {
        Ok(room) => room.cast_signed(),
        Err(reply) => return Ok(reply),
    };
    if !usize::try_from(room).is_ok_and(|room| room >= part.surround.len()) {
        return Ok(Status::InvalidParameter.reply());
    }
    let told = part.told_colors();
    let written = abi::batch(ctx.process(), ctx.env(), |memory| {
        let mut at = colors;
        for color in &part.surround {
            memory.write_u32(at, *color)?;
            at = at.wrapping_add(4);
        }
        memory.write_u32(count, told)
    })?;
    Ok(Reply::after(ctx.or_raise(written), Status::Ok.reply()))
}

/// `GdipGetPathGradientTransform(筆, 行列)`。
///
/// # 契約
/// - 拒む: [`give_turn`] の拒むもの
/// - 後: [`give_turn`] の答え @test(sake::guests gdippgrad::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, GpMatrix)) -> Result<Reply, End>)]
pub(super) fn gdip_get_path_gradient_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, handles: (GpBrush, GpMatrix)) -> Result<Reply, End> {
    give_turn::<PathGradient>(ctx, "GdipGetPathGradientTransform", handles)
}

/// `GdipGetPathGradientWrapMode(筆, INT の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_kind`] の拒むもの
/// - 後: [`tell_kind`] の答えで、塗り方の番号 @test(sake::guests gdippgrad::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
pub(super) fn gdip_get_path_gradient_wrap_mode(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_kind(ctx, "GdipGetPathGradientWrapMode", brush.0, out, |part: &PathGradient| [part.wrap])
}
