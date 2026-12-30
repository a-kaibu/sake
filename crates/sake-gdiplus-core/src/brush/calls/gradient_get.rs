//! 道のグラデーションの筆の設定を読む関数。

use sake_gdiplus_rules::blend::Blend;
use sake_gdiplus_rules::path_gradient::PathGradient;
use sake_gdiplus_rules::status::Status;
use sake_vector::real::Real;
use sake_winapi::args::{DataLength, GpBrush, GpMatrix, GpPath};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::blend::{self, Pairs, colors_count};
use super::{State, held_kind, tell_kind, turning};
use crate::cases::GdiplusCase;
use crate::objects::answer;

/// 筆の囲む色の数を `out` へ書く。
fn tell_points(state: &mut State<'_>, (brush, out): (GpBrush, Va)) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let count = match held_kind::<PathGradient>(state.brushes, brush.0)? {
        Ok(part) => u32::try_from(part.surround.len()).map_err(|_| Halt::Refused(GdiplusCase::ManyPoints.into()))?,
        Err(status) => return Ok(answer(status)),
    };
    state.guest.write(out, &count.to_le_bytes())?;
    Ok(answer(Status::Ok))
}

/// `GdipGetPathGradientCenterColor(筆, 色の出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`、書けなければ access violation
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は中心の色を書いて Ok @test(sake_gdiplus_core::brush::calls::tests::a_gradient_tells_what_it_was_given)
pub fn get_path_gradient_center_color(mut state: State<'_>, (brush, out): (GpBrush, Va)) -> Result<Answer, Halt> {
    tell_kind(&mut state, brush.0, out, |part: &PathGradient| [part.color])
}

/// `GdipGetPathGradientCenterPoint(筆, 二つの REAL の出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`、書けなければ access violation
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は中心を書いて Ok @test(sake_gdiplus_core::brush::calls::tests::a_gradient_tells_what_it_was_given)
pub fn get_path_gradient_center_point(mut state: State<'_>, (brush, out): (GpBrush, Va)) -> Result<Answer, Halt> {
    tell_kind(&mut state, brush.0, out, |part: &PathGradient| [part.center.x.bits(), part.center.y.bits()])
}

/// `GdipGetPathGradientCenterPointI(筆, 二つの INT の出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`、書けなければ access violation
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は中心を丸めた数を書いて Ok @test(sake_gdiplus_core::brush::calls::tests::a_gradient_tells_what_it_was_given)
pub fn get_path_gradient_center_point_i(mut state: State<'_>, (brush, out): (GpBrush, Va)) -> Result<Answer, Halt> {
    tell_kind(&mut state, brush.0, out, |part: &PathGradient| [part.center.x.to_int(), part.center.y.to_int()])
}

/// `GdipGetPathGradientGammaCorrection(筆, BOOL の出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`、書けなければ access violation
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は渡された BOOL のままを書いて Ok @test(sake_gdiplus_core::brush::calls::tests::a_gradient_tells_what_it_was_given)
pub fn get_path_gradient_gamma_correction(mut state: State<'_>, (brush, out): (GpBrush, Va)) -> Result<Answer, Halt> {
    tell_kind(&mut state, brush.0, out, |part: &PathGradient| [part.gamma])
}

/// `GdipGetPathGradientRect(筆, 四つの REAL の出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`、書けなければ access violation
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は囲む長方形を書いて Ok @test(sake_gdiplus_core::brush::calls::tests::a_gradient_tells_what_it_was_given)
pub fn get_path_gradient_rect(mut state: State<'_>, (brush, out): (GpBrush, Va)) -> Result<Answer, Halt> {
    tell_kind(&mut state, brush.0, out, |part: &PathGradient| part.rect.map(Real::bits))
}

/// `GdipGetPathGradientRectI(筆, 四つの INT の出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`、書けなければ access violation
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は囲む長方形を丸めた数を書いて Ok @test(sake_gdiplus_core::brush::calls::tests::a_gradient_tells_what_it_was_given)
pub fn get_path_gradient_rect_i(mut state: State<'_>, (brush, out): (GpBrush, Va)) -> Result<Answer, Halt> {
    tell_kind(&mut state, brush.0, out, |part: &PathGradient| part.rect.map(Real::to_int))
}

/// `GdipGetPathGradientWrapMode(筆, INT の出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`、書けなければ access violation
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は塗り方の番号を書いて Ok @test(sake_gdiplus_core::brush::calls::tests::a_gradient_tells_what_it_was_given)
pub fn get_path_gradient_wrap_mode(mut state: State<'_>, (brush, out): (GpBrush, Va)) -> Result<Answer, Halt> {
    tell_kind(&mut state, brush.0, out, |part: &PathGradient| [part.wrap])
}

/// `GdipGetPathGradientPointCount(筆, INT の出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`、書けなければ access violation、数が多すぎれば `ManyPoints`
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は囲む色の数を書いて Ok @test(sake_gdiplus_core::brush::calls::tests::a_gradient_tells_what_it_was_given)
pub fn get_path_gradient_point_count(mut state: State<'_>, args: (GpBrush, Va)) -> Result<Answer, Halt> {
    tell_points(&mut state, args)
}

/// `GdipGetPathGradientSurroundColorCount(筆, INT の出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`、書けなければ access violation、数が多すぎれば `ManyPoints`
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は囲む色の数を書いて Ok @test(sake_gdiplus_core::brush::calls::tests::a_gradient_tells_what_it_was_given)
pub fn get_path_gradient_surround_color_count(mut state: State<'_>, args: (GpBrush, Va)) -> Result<Answer, Halt> {
    tell_points(&mut state, args)
}

/// `GdipGetPathGradientBlendCount(筆, INT の出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`、書けなければ access violation
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は係数の並びの数を書いて Ok @test(sake_gdiplus_core::brush::calls::tests::a_gradient_tells_what_it_was_given)
pub fn get_path_gradient_blend_count(mut state: State<'_>, out: (GpBrush, Va)) -> Result<Answer, Halt> {
    blend::tell_count::<PathGradient>(&mut state, out, Blend::count)
}

/// `GdipGetPathGradientPresetBlendCount(筆, INT の出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`、書けなければ access violation
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は色の並びの数 (持たなければ 0)を書いて Ok @test(sake_gdiplus_core::brush::calls::tests::a_gradient_tells_what_it_was_given)
pub fn get_path_gradient_preset_blend_count(mut state: State<'_>, out: (GpBrush, Va)) -> Result<Answer, Halt> {
    blend::tell_count::<PathGradient>(&mut state, out, colors_count)
}

/// `GdipGetPathGradientBlend(筆, 係数の出力先, 位置の出力先, 数)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`、書けなければ access violation、色の並びの係数は `PresetFactors`
/// - 後: 引数が NULL か数が 0 以下なら InvalidParameter、他は混ぜ方の並びを書く。並びより短ければ InsufficientBuffer @test(sake_gdiplus_core::brush::calls::tests::a_gradient_tells_what_it_was_given)
pub fn get_path_gradient_blend(mut state: State<'_>, args: (GpBrush, Va, Va, DataLength)) -> Result<Answer, Halt> {
    blend::give::<PathGradient>(&mut state, args, Pairs::of_factors)
}

/// `GdipGetPathGradientPresetBlend(筆, 色の出力先, 位置の出力先, 数)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`、書けなければ access violation、数が多すぎれば `ManyPoints`
/// - 後: 筆と色の出力先があって数が負なら OutOfMemory、他は [`Pairs::of_last_colors`] を書く @test(sake_gdiplus_core::brush::calls::tests::a_gradient_tells_what_it_was_given)
pub fn get_path_gradient_preset_blend(mut state: State<'_>, (brush, colors, places, count): (GpBrush, Va, Va, DataLength)) -> Result<Answer, Halt> {
    if brush.0 != 0 && colors.get() != 0 && count.0.cast_signed() < 0 {
        return Ok(answer(Status::OutOfMemory));
    }
    blend::give::<PathGradient>(&mut state, (brush, colors, places, count), Pairs::of_last_colors)
}

/// `GdipGetPathGradientFocusScales(筆, 横の倍率の出力先, 縦の倍率の出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`、書けなければ access violation
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は二つの倍率を書いて Ok @test(sake_gdiplus_core::brush::calls::tests::a_gradient_tells_what_it_was_given)
pub fn get_path_gradient_focus_scales(mut state: State<'_>, (brush, across, down): (GpBrush, Va, Va)) -> Result<Answer, Halt> {
    if across.get() == 0 || down.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let [x, y] = match held_kind::<PathGradient>(state.brushes, brush.0)? {
        Ok(part) => part.focus,
        Err(status) => return Ok(answer(status)),
    };
    state.guest.write(across, &x.bits().to_le_bytes())?;
    state.guest.write(down, &y.bits().to_le_bytes())?;
    Ok(answer(Status::Ok))
}

/// `GdipGetPathGradientSurroundColorsWithCount(筆, 色の出力先, 数)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`、書けなければ access violation、数が読めなければ access violation
/// - 後: 色の出力先か筆が NULL か数が色の数より少なければ InvalidParameter、他は色を書いて数を [`PathGradient::told_colors`] にして Ok @test(sake_gdiplus_core::brush::calls::tests::a_gradient_tells_what_it_was_given)
pub fn get_path_gradient_surround_colors_with_count(mut state: State<'_>, (brush, colors, count): (GpBrush, Va, Va)) -> Result<Answer, Halt> {
    if colors.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let part = match held_kind::<PathGradient>(state.brushes, brush.0)? {
        Ok(part) => part,
        Err(status) => return Ok(answer(status)),
    };
    let room = u32::from_le_bytes(state.guest.read::<4>(count)?).cast_signed();
    if !usize::try_from(room).is_ok_and(|room| room >= part.surround.len()) {
        return Ok(answer(Status::InvalidParameter));
    }
    let mut at = colors;
    for color in &part.surround {
        state.guest.write(at, &color.to_le_bytes())?;
        at = at.wrapping_add(4);
    }
    state.guest.write(count, &part.told_colors().to_le_bytes())?;
    Ok(answer(Status::Ok))
}

/// `GdipGetPathGradientTransform(筆, 行列)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`、書けなければ access violation
/// - 後: 筆か行列が NULL なら InvalidParameter、他は行列の要素を替えて Ok @test(sake_gdiplus_core::brush::calls::tests::a_gradient_tells_what_it_was_given)
pub fn get_path_gradient_transform(mut state: State<'_>, handles: (GpBrush, GpMatrix)) -> Result<Answer, Halt> {
    turning::give_turn::<PathGradient>(&mut state, handles)
}

/// `GdipGetPathGradientPath(筆, 道)`。
///
/// # 契約
/// - 後: Windows と同じく何もせずに NotImplemented @test(sake_gdiplus_core::brush::calls::tests::a_gradient_tells_what_it_was_given)
pub const fn get_path_gradient_path(_state: State<'_>, (_, _): (GpBrush, GpPath)) -> Result<Answer, Halt> {
    Ok(answer(Status::NotImplemented))
}
