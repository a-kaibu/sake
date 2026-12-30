//! 線のグラデーションの筆の設定と変換を替える関数。

use sake_gdiplus_rules::blend::Blend;
use sake_gdiplus_rules::line::Line;
use sake_gdiplus_rules::status::Status;
use sake_vector::real::Real;
use sake_winapi::args::{Bool32, Color, DataLength, EnumNumber, GpBrush, GpMatrix};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{State, blend, change_kind, turning};
use crate::objects::answer;

/// `GdipSetLineColors(筆, 始めの色, 終わりの色)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`
/// - 後: 筆が NULL なら InvalidParameter、他は二つの色を替えて Ok @test(sake_gdiplus_core::brush::calls::tests::a_line_brush_keeps_what_it_was_given)
pub fn set_line_colors(state: State<'_>, (brush, first, last): (GpBrush, Color, Color)) -> Result<Answer, Halt> {
    change_kind(state.brushes, brush.0, |line: &mut Line| {
        line.colors = [first.0, last.0];
        Ok(())
    })
}

/// `GdipSetLineGammaCorrection(筆, BOOL)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`
/// - 後: 筆が NULL なら InvalidParameter、他はガンマの直しを替えて Ok @test(sake_gdiplus_core::brush::calls::tests::a_line_brush_keeps_what_it_was_given)
pub fn set_line_gamma_correction(state: State<'_>, (brush, gamma): (GpBrush, Bool32)) -> Result<Answer, Halt> {
    change_kind(state.brushes, brush.0, |line: &mut Line| {
        line.gamma = gamma.0;
        Ok(())
    })
}

/// `GdipSetLineWrapMode(筆, 塗り方)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`
/// - 後: 筆が NULL か塗り方が 4 なら InvalidParameter、他は [`Line::rewrap`] で替えて Ok @test(sake_gdiplus_core::brush::calls::tests::a_line_brush_keeps_what_it_was_given)
pub fn set_line_wrap_mode(state: State<'_>, (brush, wrap): (GpBrush, EnumNumber)) -> Result<Answer, Halt> {
    change_kind(state.brushes, brush.0, |line: &mut Line| line.rewrap(wrap.0))
}

/// `GdipSetLineLinearBlend(筆, 頂の場所, 高さ)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`
/// - 後: 筆が NULL なら InvalidParameter、他は混ぜ方を [`Blend::triangle`] に替えて Ok @test(sake_gdiplus_core::brush::calls::tests::a_line_brush_keeps_what_it_was_given)
pub fn set_line_linear_blend(mut state: State<'_>, (brush, focus, scale): (GpBrush, Real, Real)) -> Result<Answer, Halt> {
    blend::reshape::<Line>(&mut state, brush, Blend::triangle(focus, scale))
}

/// `GdipSetLineSigmaBlend(筆, 頂の場所, 高さ)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`
/// - 後: 筆が NULL なら InvalidParameter、他は混ぜ方を [`Blend::sigma`] に替えて Ok @test(sake_gdiplus_core::brush::calls::tests::a_line_brush_keeps_what_it_was_given)
pub fn set_line_sigma_blend(mut state: State<'_>, (brush, focus, scale): (GpBrush, Real, Real)) -> Result<Answer, Halt> {
    blend::reshape::<Line>(&mut state, brush, Blend::sigma(focus, scale))
}

/// `GdipSetLineBlend(筆, 値, 位置, 数)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`、数が多ければ `ManyPoints`、読めなければ access violation
/// - 後: 筆か値か位置が NULL か数が 0 以下なら InvalidParameter、他は混ぜ方を [`Blend::of_factor_words`] に替えて Ok @test(sake_gdiplus_core::brush::calls::tests::a_line_brush_keeps_what_it_was_given)
pub fn set_line_blend(mut state: State<'_>, (brush, values, places, count): (GpBrush, Va, Va, DataLength)) -> Result<Answer, Halt> {
    if places.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    blend::replace::<Line>(&mut state, (brush, values, places, count), Blend::of_factor_words)
}

/// `GdipSetLinePresetBlend(筆, 値, 位置, 数)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`、数が多ければ `ManyPoints`、読めなければ access violation
/// - 後: 筆か値か位置が NULL か数が 0 以下なら InvalidParameter、他は混ぜ方を [`Blend::of_colors`] に替えて Ok @test(sake_gdiplus_core::brush::calls::tests::a_line_brush_keeps_what_it_was_given)
pub fn set_line_preset_blend(mut state: State<'_>, (brush, values, places, count): (GpBrush, Va, Va, DataLength)) -> Result<Answer, Halt> {
    if places.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    blend::replace::<Line>(&mut state, (brush, values, places, count), Blend::of_colors)
}

/// `GdipResetLineTransform(筆)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`
/// - 後: 筆が NULL なら InvalidParameter、他は行列を恒等にして Ok @test(sake_gdiplus_core::brush::calls::tests::a_line_brush_keeps_what_it_was_given)
pub fn reset_line_transform(mut state: State<'_>, (brush,): (GpBrush,)) -> Result<Answer, Halt> {
    turning::straighten::<Line>(&mut state, brush)
}

/// `GdipTranslateLineTransform(筆, x, y, 順)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`
/// - 後: 筆が NULL か順が 0 でも 1 でもなければ InvalidParameter、他は移動を掛けて Ok @test(sake_gdiplus_core::brush::calls::tests::a_line_brush_keeps_what_it_was_given)
pub fn translate_line_transform(mut state: State<'_>, (brush, x, y, order): (GpBrush, Real, Real, EnumNumber)) -> Result<Answer, Halt> {
    turning::turn::<Line>(&mut state, (brush, order), |matrix, order| matrix.translated(x, y, order))
}

/// `GdipScaleLineTransform(筆, x, y, 順)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`
/// - 後: 筆が NULL か順が 0 でも 1 でもなければ InvalidParameter、他は倍率を掛けて Ok @test(sake_gdiplus_core::brush::calls::tests::a_line_brush_keeps_what_it_was_given)
pub fn scale_line_transform(mut state: State<'_>, (brush, x, y, order): (GpBrush, Real, Real, EnumNumber)) -> Result<Answer, Halt> {
    turning::turn::<Line>(&mut state, (brush, order), |matrix, order| matrix.scaled(x, y, order))
}

/// `GdipRotateLineTransform(筆, 角, 順)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`
/// - 後: 筆が NULL か順が 0 でも 1 でもなければ InvalidParameter、他は回転を掛けて Ok @test(sake_gdiplus_core::brush::calls::tests::a_line_brush_keeps_what_it_was_given)
pub fn rotate_line_transform(mut state: State<'_>, (brush, angle, order): (GpBrush, Real, EnumNumber)) -> Result<Answer, Halt> {
    turning::turn::<Line>(&mut state, (brush, order), |matrix, order| matrix.rotated(angle, order))
}

/// `GdipSetLineTransform(筆, 行列)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`
/// - 後: 筆か行列が NULL か逆の無い行列なら InvalidParameter、他は筆の行列を替えて Ok @test(sake_gdiplus_core::brush::calls::tests::a_line_brush_keeps_what_it_was_given)
pub fn set_line_transform(mut state: State<'_>, handles: (GpBrush, GpMatrix)) -> Result<Answer, Halt> {
    turning::set_turn::<Line>(&mut state, handles, |_, by| *by)
}

/// `GdipMultiplyLineTransform(筆, 行列, 順)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`
/// - 後: [`turning::multiply`] の答え @test(sake_gdiplus_core::brush::calls::tests::a_line_brush_keeps_what_it_was_given)
pub fn multiply_line_transform(mut state: State<'_>, args: (GpBrush, GpMatrix, EnumNumber)) -> Result<Answer, Halt> {
    turning::multiply::<Line>(&mut state, args)
}
