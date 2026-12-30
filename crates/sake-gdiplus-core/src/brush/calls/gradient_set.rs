//! 道のグラデーションの筆の設定と変換を替える関数。

use sake_gdiplus_rules::Point;
use sake_gdiplus_rules::blend::Blend;
use sake_gdiplus_rules::path_gradient::PathGradient;
use sake_gdiplus_rules::status::Status;
use sake_vector::real::Real;
use sake_winapi::args::{Bool32, Color, DataLength, EnumNumber, GpBrush, GpMatrix};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{State, blend, change_kind, held_kind, turning};
use crate::objects::{answer, refused, whole, words};

/// 中心を、`point` の二つの値を `real` で読んだ点にする。
fn move_center(state: &mut State<'_>, (brush, point): (GpBrush, Va), real: fn(u32) -> Real) -> Result<Answer, Halt> {
    if brush.0 == 0 || point.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let [x, y] = words::<2>(&mut state.guest, point)?.map(real);
    change_kind(state.brushes, brush.0, |part: &mut PathGradient| {
        part.center = Point { x, y };
        Ok(())
    })
}

/// `GdipSetPathGradientCenterColor(筆, 色)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`
/// - 後: 筆が NULL なら InvalidParameter、他は中心の色を替えて Ok @test(sake_gdiplus_core::brush::calls::tests::a_gradient_tells_what_it_was_given)
pub fn set_path_gradient_center_color(state: State<'_>, (brush, color): (GpBrush, Color)) -> Result<Answer, Halt> {
    change_kind(state.brushes, brush.0, |part: &mut PathGradient| {
        part.color = color.0;
        Ok(())
    })
}

/// `GdipSetPathGradientFocusScales(筆, 横の倍率, 縦の倍率)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`
/// - 後: 筆が NULL なら InvalidParameter、他は倍率を替えて Ok @test(sake_gdiplus_core::brush::calls::tests::a_gradient_tells_what_it_was_given)
pub fn set_path_gradient_focus_scales(state: State<'_>, (brush, across, down): (GpBrush, Real, Real)) -> Result<Answer, Halt> {
    change_kind(state.brushes, brush.0, |part: &mut PathGradient| {
        part.focus = [across, down];
        Ok(())
    })
}

/// `GdipSetPathGradientGammaCorrection(筆, BOOL)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`
/// - 後: 筆が NULL なら InvalidParameter、他はガンマの直しを替えて Ok @test(sake_gdiplus_core::brush::calls::tests::a_gradient_tells_what_it_was_given)
pub fn set_path_gradient_gamma_correction(state: State<'_>, (brush, gamma): (GpBrush, Bool32)) -> Result<Answer, Halt> {
    change_kind(state.brushes, brush.0, |part: &mut PathGradient| {
        part.gamma = gamma.0;
        Ok(())
    })
}

/// `GdipSetPathGradientWrapMode(筆, 塗り方)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`
/// - 後: 筆が NULL なら InvalidParameter、他は [`PathGradient::rewrap`] で替えて Ok @test(sake_gdiplus_core::brush::calls::tests::a_gradient_tells_what_it_was_given)
pub fn set_path_gradient_wrap_mode(state: State<'_>, (brush, wrap): (GpBrush, EnumNumber)) -> Result<Answer, Halt> {
    change_kind(state.brushes, brush.0, |part: &mut PathGradient| {
        part.rewrap(wrap.0);
        Ok(())
    })
}

/// `GdipSetPathGradientCenterPoint(筆, 点)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`、読めなければ access violation
/// - 後: 筆か点が NULL なら InvalidParameter、他は中心を替えて Ok @test(sake_gdiplus_core::brush::calls::tests::a_gradient_tells_what_it_was_given)
pub fn set_path_gradient_center_point(mut state: State<'_>, args: (GpBrush, Va)) -> Result<Answer, Halt> {
    move_center(&mut state, args, Real::from_bits)
}

/// `GdipSetPathGradientCenterPointI(筆, 整数の点)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`、読めなければ access violation
/// - 後: 筆か点が NULL なら InvalidParameter、他は中心を替えて Ok @test(sake_gdiplus_core::brush::calls::tests::a_gradient_tells_what_it_was_given)
pub fn set_path_gradient_center_point_i(mut state: State<'_>, args: (GpBrush, Va)) -> Result<Answer, Halt> {
    move_center(&mut state, args, whole)
}

/// `GdipSetPathGradientLinearBlend(筆, 頂の場所, 高さ)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`
/// - 後: 筆が NULL なら InvalidParameter、他は混ぜ方を [`Blend::triangle`] に替えて Ok @test(sake_gdiplus_core::brush::calls::tests::a_gradient_tells_what_it_was_given)
pub fn set_path_gradient_linear_blend(mut state: State<'_>, (brush, focus, scale): (GpBrush, Real, Real)) -> Result<Answer, Halt> {
    blend::reshape::<PathGradient>(&mut state, brush, Blend::triangle(focus, scale))
}

/// `GdipSetPathGradientSigmaBlend(筆, 頂の場所, 高さ)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`
/// - 後: 筆が NULL なら InvalidParameter、他は混ぜ方を [`Blend::sigma`] に替えて Ok @test(sake_gdiplus_core::brush::calls::tests::a_gradient_tells_what_it_was_given)
pub fn set_path_gradient_sigma_blend(mut state: State<'_>, (brush, focus, scale): (GpBrush, Real, Real)) -> Result<Answer, Halt> {
    blend::reshape::<PathGradient>(&mut state, brush, Blend::sigma(focus, scale))
}

/// `GdipSetPathGradientBlend(筆, 係数, 位置, 数)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`、数が多ければ `ManyPoints`、読めなければ access violation
/// - 後: 筆か値か位置が NULL か数が 0 以下なら InvalidParameter、他は混ぜ方を [`Blend::of_factor_words`] に替えて Ok @test(sake_gdiplus_core::brush::calls::tests::a_gradient_tells_what_it_was_given)
pub fn set_path_gradient_blend(mut state: State<'_>, (brush, values, places, count): (GpBrush, Va, Va, DataLength)) -> Result<Answer, Halt> {
    if places.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    blend::replace::<PathGradient>(&mut state, (brush, values, places, count), Blend::of_factor_words)
}

/// `GdipSetPathGradientPresetBlend(筆, 色, 位置, 数)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`、数が多ければ `ManyPoints`、読めなければ access violation
/// - 後: 筆か値が NULL か数が 0 以下なら InvalidParameter、他は混ぜ方を [`Blend::of_colors`] に替えて Ok @test(sake_gdiplus_core::brush::calls::tests::a_gradient_tells_what_it_was_given)
pub fn set_path_gradient_preset_blend(mut state: State<'_>, args: (GpBrush, Va, Va, DataLength)) -> Result<Answer, Halt> {
    blend::replace::<PathGradient>(&mut state, args, Blend::of_colors)
}

/// `GdipSetPathGradientSurroundColorsWithCount(筆, 色, 数)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`、読めなければ access violation
/// - 後: 起きていなければ GdiplusNotInitialized、色が NULL なら InvalidParameter。数が 0 以下か点の数より多ければ InvalidParameter、他は囲む色を [`PathGradient::surround_with`] で替えて Ok @test(sake_gdiplus_core::brush::calls::tests::a_gradient_tells_what_it_was_given)
pub fn set_path_gradient_surround_colors_with_count(mut state: State<'_>, (brush, colors, count): (GpBrush, Va, Va)) -> Result<Answer, Halt> {
    if let Some(status) = refused(state.running, &[colors]) {
        return Ok(answer(status));
    }
    let points = match held_kind::<PathGradient>(state.brushes, brush.0)? {
        Ok(part) => part.surround.len(),
        Err(status) => return Ok(answer(status)),
    };
    let given = u32::from_le_bytes(state.guest.read::<4>(count)?).cast_signed();
    let given = match usize::try_from(given) {
        Ok(given) if given > 0 && given <= points => given,
        Ok(_) | Err(_) => return Ok(answer(Status::InvalidParameter)),
    };
    let mut held = Vec::new();
    let mut at = colors;
    for _ in 0..given {
        held.push(u32::from_le_bytes(state.guest.read::<4>(at)?));
        at = at.wrapping_add(4);
    }
    change_kind(state.brushes, brush.0, |part: &mut PathGradient| {
        part.surround_with(&held);
        Ok(())
    })
}

/// `GdipResetPathGradientTransform(筆)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`
/// - 後: 筆が NULL なら InvalidParameter、他は行列を恒等にして Ok @test(sake_gdiplus_core::brush::calls::tests::a_gradient_tells_what_it_was_given)
pub fn reset_path_gradient_transform(mut state: State<'_>, (brush,): (GpBrush,)) -> Result<Answer, Halt> {
    turning::straighten::<PathGradient>(&mut state, brush)
}

/// `GdipTranslatePathGradientTransform(筆, x, y, 順)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`
/// - 後: 筆が NULL か順が 0 でも 1 でもなければ InvalidParameter、他は移動を掛けて Ok @test(sake_gdiplus_core::brush::calls::tests::a_gradient_tells_what_it_was_given)
pub fn translate_path_gradient_transform(mut state: State<'_>, (brush, x, y, order): (GpBrush, Real, Real, EnumNumber)) -> Result<Answer, Halt> {
    turning::turn::<PathGradient>(&mut state, (brush, order), |matrix, order| matrix.translated(x, y, order))
}

/// `GdipScalePathGradientTransform(筆, x, y, 順)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`
/// - 後: 筆が NULL か順が 0 でも 1 でもなければ InvalidParameter、他は倍率を掛けて Ok @test(sake_gdiplus_core::brush::calls::tests::a_gradient_tells_what_it_was_given)
pub fn scale_path_gradient_transform(mut state: State<'_>, (brush, x, y, order): (GpBrush, Real, Real, EnumNumber)) -> Result<Answer, Halt> {
    turning::turn::<PathGradient>(&mut state, (brush, order), |matrix, order| matrix.scaled(x, y, order))
}

/// `GdipRotatePathGradientTransform(筆, 角, 順)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`
/// - 後: 筆が NULL か順が 0 でも 1 でもなければ InvalidParameter、他は回転を掛けて Ok @test(sake_gdiplus_core::brush::calls::tests::a_gradient_tells_what_it_was_given)
pub fn rotate_path_gradient_transform(mut state: State<'_>, (brush, angle, order): (GpBrush, Real, EnumNumber)) -> Result<Answer, Halt> {
    turning::turn::<PathGradient>(&mut state, (brush, order), |matrix, order| matrix.rotated(angle, order))
}

/// `GdipSetPathGradientTransform(筆, 行列)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`
/// - 後: 筆か行列が NULL か逆の無い行列なら InvalidParameter、他は筆の行列を替えて Ok @test(sake_gdiplus_core::brush::calls::tests::a_gradient_tells_what_it_was_given)
pub fn set_path_gradient_transform(mut state: State<'_>, handles: (GpBrush, GpMatrix)) -> Result<Answer, Halt> {
    turning::set_turn::<PathGradient>(&mut state, handles, |_, by| *by)
}

/// `GdipMultiplyPathGradientTransform(筆, 行列, 順)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`
/// - 後: [`turning::multiply`] の答え @test(sake_gdiplus_core::brush::calls::tests::a_gradient_tells_what_it_was_given)
pub fn multiply_path_gradient_transform(mut state: State<'_>, args: (GpBrush, GpMatrix, EnumNumber)) -> Result<Answer, Halt> {
    turning::multiply::<PathGradient>(&mut state, args)
}
