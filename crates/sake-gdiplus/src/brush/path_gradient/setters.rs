//! パスのグラデーションの筆の設定と変換を替える。

use super::*;

/// 中心の点を `point` に替える。数は `real` で読む。
///
/// # 契約
/// - 拒む: [`change_kind`] の拒むもの、kome の失敗なら `End`
/// - 後: 筆か点が NULL なら InvalidParameter、他は中心だけを替えて Ok。点を読めなければ access violation @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 点を読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (u32, Va), fn(u32) -> Real) -> Result<Reply, End>)]
pub(super) fn move_center(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (brush, point): (u32, Va), real: fn(u32) -> Real) -> Result<Reply, End> {
    if brush == 0 || point.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    match ctx.read_or_raise::<[u32; 2]>(point)? {
        Ok(words) => change_kind(ctx, api, brush, |part: &mut PathGradient| {
            let [x, y] = words.map(real);
            part.center = Point { x, y };
            Ok(())
        }),
        Err(reply) => Ok(reply),
    }
}

/// `GdipMultiplyPathGradientTransform(筆, 行列, 順)`。
///
/// # 契約
/// - 拒む: [`multiply_turn`] の拒むもの
/// - 後: [`multiply_turn`] の答え @test(sake::guests gdippgrad::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, GpMatrix, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn gdip_multiply_path_gradient_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, args: (GpBrush, GpMatrix, EnumNumber)) -> Result<Reply, End> {
    multiply_turn::<PathGradient>(ctx, "GdipMultiplyPathGradientTransform", args)
}

/// `GdipResetPathGradientTransform(筆)`。
///
/// # 契約
/// - 拒む: [`straighten_brush`] の拒むもの
/// - 後: [`straighten_brush`] の答え @test(sake::guests gdippgrad::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush,)) -> Result<Reply, End>)]
pub(super) fn gdip_reset_path_gradient_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush,): (GpBrush,)) -> Result<Reply, End> {
    straighten_brush::<PathGradient>(ctx, "GdipResetPathGradientTransform", brush.0)
}

/// `GdipRotatePathGradientTransform(筆, 角, 順)`。
///
/// # 契約
/// - 拒む: [`turn_brush`] の拒むもの
/// - 後: [`turn_brush`] の答えで、回転を掛ける @test(sake::guests gdippgrad::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Real, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn gdip_rotate_path_gradient_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, angle, order): (GpBrush, Real, EnumNumber)) -> Result<Reply, End> {
    turn_brush::<PathGradient, _>(ctx, "GdipRotatePathGradientTransform", (brush.0, order.0), |matrix, order| matrix.rotated(angle, order))
}

/// `GdipScalePathGradientTransform(筆, x, y, 順)`。
///
/// # 契約
/// - 拒む: [`turn_brush`] の拒むもの
/// - 後: [`turn_brush`] の答えで、倍率を掛ける @test(sake::guests gdippgrad::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Real, Real, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn gdip_scale_path_gradient_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, x, y, order): (GpBrush, Real, Real, EnumNumber)) -> Result<Reply, End> {
    turn_brush::<PathGradient, _>(ctx, "GdipScalePathGradientTransform", (brush.0, order.0), |matrix, order| matrix.scaled(x, y, order))
}

/// `GdipSetPathGradientBlend(筆, 係数, 位置, 数)`。
///
/// # 契約
/// - 拒む: [`replace_blend`] の拒むもの
/// - 後: 位置が NULL なら InvalidParameter、他は [`replace_blend`] の答えで、混ぜ方を [`Blend::of_factor_words`] に替える @test(sake::guests gdippgblend::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 並びを読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn gdip_set_path_gradient_blend(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, values, places, count): (GpBrush, Va, Va, DataLength)) -> Result<Reply, End> {
    if places.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    replace_blend::<PathGradient, _>(ctx, "GdipSetPathGradientBlend", (brush, values, places, count), Blend::of_factor_words)
}

/// `GdipSetPathGradientCenterColor(筆, ARGB)`。
///
/// # 契約
/// - 拒む: [`change_kind`] の拒むもの
/// - 後: [`change_kind`] の答えで、中心の色を替える @test(sake::guests gdippgrad::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Color)) -> Result<Reply, End>)]
pub(super) fn gdip_set_path_gradient_center_color(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, color): (GpBrush, Color)) -> Result<Reply, End> {
    change_kind(ctx, "GdipSetPathGradientCenterColor", brush.0, |part: &mut PathGradient| {
        part.color = color.0;
        Ok(())
    })
}

/// `GdipSetPathGradientCenterPoint(筆, 点)`。
///
/// # 契約
/// - 拒む: [`move_center`] の拒むもの
/// - 後: [`move_center`] の答え @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 点を読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
pub(super) fn gdip_set_path_gradient_center_point(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, point): (GpBrush, Va)) -> Result<Reply, End> {
    move_center(ctx, "GdipSetPathGradientCenterPoint", (brush.0, point), Real::from_bits)
}

/// `GdipSetPathGradientCenterPointI(筆, 整数の点)`。
///
/// # 契約
/// - 拒む: [`move_center`] の拒むもの
/// - 後: [`move_center`] の答えで、整数は最も近い REAL に直す @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 点を読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
pub(super) fn gdip_set_path_gradient_center_point_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, point): (GpBrush, Va)) -> Result<Reply, End> {
    move_center(ctx, "GdipSetPathGradientCenterPointI", (brush.0, point), whole)
}

/// `GdipSetPathGradientFocusScales(筆, 横の倍率, 縦の倍率)`。
///
/// # 契約
/// - 拒む: [`change_kind`] の拒むもの
/// - 後: [`change_kind`] の答えで、倍率を確かめずに替える @test(sake::guests gdippgrad::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Real, Real)) -> Result<Reply, End>)]
pub(super) fn gdip_set_path_gradient_focus_scales(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, across, down): (GpBrush, Real, Real)) -> Result<Reply, End> {
    change_kind(ctx, "GdipSetPathGradientFocusScales", brush.0, |part: &mut PathGradient| {
        part.focus = [across, down];
        Ok(())
    })
}

/// `GdipSetPathGradientGammaCorrection(筆, BOOL)`。
///
/// # 契約
/// - 拒む: [`change_kind`] の拒むもの
/// - 後: [`change_kind`] の答えで、ガンマの直しを替える @test(sake::guests gdippgrad::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Bool32)) -> Result<Reply, End>)]
pub(super) fn gdip_set_path_gradient_gamma_correct_ion(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, gamma): (GpBrush, Bool32)) -> Result<Reply, End> {
    change_kind(ctx, "GdipSetPathGradientGammaCorrection", brush.0, |part: &mut PathGradient| {
        part.gamma = gamma.0;
        Ok(())
    })
}

/// `GdipSetPathGradientLinearBlend(筆, 頂の場所, 高さ)`。
///
/// # 契約
/// - 拒む: [`reshape_blend`] の拒むもの
/// - 後: [`reshape_blend`] の答えで、混ぜ方を [`Blend::triangle`] に替える @test(sake::guests gdippgblend::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Real, Real)) -> Result<Reply, End>)]
pub(super) fn gdip_set_path_gradient_linear_blend(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, focus, scale): (GpBrush, Real, Real)) -> Result<Reply, End> {
    reshape_blend::<PathGradient>(ctx, "GdipSetPathGradientLinearBlend", brush.0, Blend::triangle(focus, scale))
}

/// `GdipSetPathGradientPresetBlend(筆, 色, 位置, 数)`。
///
/// # 契約
/// - 拒む: [`replace_blend`] の拒むもの
/// - 後: [`replace_blend`] の答えで、混ぜ方を [`Blend::of_colors`] に替える @test(sake::guests gdippgblend::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 並びを読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn gdip_set_path_gradient_preset_blend(ctx: &mut Ctx<'_, '_, Gdiplus>, args: (GpBrush, Va, Va, DataLength)) -> Result<Reply, End> {
    replace_blend::<PathGradient, _>(ctx, "GdipSetPathGradientPresetBlend", args, Blend::of_colors)
}

/// `GdipSetPathGradientSigmaBlend(筆, 頂の場所, 高さ)`。
///
/// # 契約
/// - 拒む: [`reshape_blend`] の拒むもの
/// - 後: [`reshape_blend`] の答えで、混ぜ方を [`Blend::sigma`] に替える @test(sake::guests gdippgblend::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Real, Real)) -> Result<Reply, End>)]
pub(super) fn gdip_set_path_gradient_sigma_blend(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, focus, scale): (GpBrush, Real, Real)) -> Result<Reply, End> {
    reshape_blend::<PathGradient>(ctx, "GdipSetPathGradientSigmaBlend", brush.0, Blend::sigma(focus, scale))
}

/// `GdipSetPathGradientSurroundColorsWithCount(筆, ARGB の並び, 数)`。
///
/// # 契約
/// - 拒む: [`held_kind`] の拒むもの、kome の失敗なら `End`
/// - 後: 起きていなければ GdiplusNotInitialized、筆か色が NULL か、数が 0 以下か点の数より多ければ InvalidParameter で何も変えない。他は点ごとの色を替えて Ok。足りない点は渡された終わりの色になる。読めなければ (数が NULL でも) access violation @test(sake::guests gdippgrad::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 並びを読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va, Va)) -> Result<Reply, End>)]
pub(super) fn gdip_set_path_gradient_surround_colors_with_count(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, colors, count): (GpBrush, Va, Va)) -> Result<Reply, End> {
    const API: &str = "GdipSetPathGradientSurroundColorsWithCount";
    if let Some(status) = objects::refused_output(ctx, colors) {
        return Ok(status.reply());
    }
    let points = match held_kind::<PathGradient>(ctx, API, brush.0)? {
        Ok(part) => part.surround.len(),
        Err(status) => return Ok(status.reply()),
    };
    let given = match ctx.read_or_raise::<u32>(count)? {
        Ok(given) => given.cast_signed(),
        Err(reply) => return Ok(reply),
    };
    let given = match usize::try_from(given) {
        Ok(given) if given > 0 && given <= points => given,
        Ok(_) | Err(_) => return Ok(Status::InvalidParameter.reply()),
    };
    let read = abi::batch(ctx.process(), ctx.env(), |memory| {
        let mut held = Vec::new();
        let mut at = colors;
        for _ in 0..given {
            held.push(memory.read_u32(at)?);
            at = at.wrapping_add(4);
        }
        Ok(held)
    })?;
    match ctx.or_raise(read) {
        Ok(held) => change_kind(ctx, API, brush.0, |part: &mut PathGradient| {
            part.surround_with(&held);
            Ok(())
        }),
        Err(reply) => Ok(reply),
    }
}

/// `GdipSetPathGradientTransform(筆, 行列)`。
///
/// # 契約
/// - 拒む: [`set_turn`] の拒むもの
/// - 後: [`set_turn`] の答えで、筆の行列を渡された行列に替える @test(sake::guests gdippgrad::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, GpMatrix)) -> Result<Reply, End>)]
pub(super) fn gdip_set_path_gradient_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, handles: (GpBrush, GpMatrix)) -> Result<Reply, End> {
    set_turn::<PathGradient, _>(ctx, "GdipSetPathGradientTransform", handles, |_, by| *by)
}

/// `GdipSetPathGradientWrapMode(筆, 塗り方)`。
///
/// # 契約
/// - 拒む: [`change_kind`] の拒むもの
/// - 後: [`change_kind`] の答えで、塗り方を [`PathGradient::rewrap`] で替える @test(sake::guests gdippgrad::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn gdip_set_path_gradient_wrap_mode(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, wrap): (GpBrush, EnumNumber)) -> Result<Reply, End> {
    change_kind(ctx, "GdipSetPathGradientWrapMode", brush.0, |part: &mut PathGradient| {
        part.rewrap(wrap.0);
        Ok(())
    })
}

/// `GdipTranslatePathGradientTransform(筆, x, y, 順)`。
///
/// # 契約
/// - 拒む: [`turn_brush`] の拒むもの
/// - 後: [`turn_brush`] の答えで、移動を掛ける @test(sake::guests gdippgrad::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Real, Real, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn gdip_translate_path_gradient_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, x, y, order): (GpBrush, Real, Real, EnumNumber)) -> Result<Reply, End> {
    turn_brush::<PathGradient, _>(ctx, "GdipTranslatePathGradientTransform", (brush.0, order.0), |matrix, order| matrix.translated(x, y, order))
}
