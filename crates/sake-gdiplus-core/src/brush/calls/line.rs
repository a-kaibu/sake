//! 線のグラデーションの筆を作る関数と読む関数。作る計算は [`sake_gdiplus_rules::line`] にある。

use sake_gdiplus_rules::blend::Blend;
use sake_gdiplus_rules::brush::Brush;
use sake_gdiplus_rules::line::{Line, mode_angle, wraps};
use sake_gdiplus_rules::Point;
use sake_gdiplus_rules::status::Status;
use sake_vector::real::Real;
use sake_winapi::args::{Bool32, Color, DataLength, EnumNumber, GpBrush, GpMatrix};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::blend::{self, Pairs, colors_count};
use super::{State, tell_kind, turning};
use crate::objects::{Shelf, answer, give, give_nothing, refused, whole, words};

/// 線のグラデーション `line` のポインタを `out` へ書く。作れなければ NULL を書いて OutOfMemory。
fn give_line(mut state: State<'_>, line: Option<Line>, out: Va) -> Result<Answer, Halt> {
    match line {
        Some(line) => give(Shelf { made: state.made, table: state.brushes }, &mut state.guest, Brush::Line(line), out),
        None => give_nothing(&mut state.guest, Status::OutOfMemory, out),
    }
}

/// 二点の間の線のグラデーションを作る。引数は (始めの点, 終わりの点, 始めの色, 終わりの色, 塗り方, 出力先) で、数は `real` で読む。
fn between(mut state: State<'_>, (from, to, first, last, wrap, out): (Va, Va, Color, Color, EnumNumber, Va), real: fn(u32) -> Real) -> Result<Answer, Halt> {
    if let Some(status) = refused(state.running, &[out]) {
        return Ok(answer(status));
    }
    if from.get() == 0 || to.get() == 0 || !wraps(wrap.0) {
        return Ok(answer(Status::InvalidParameter));
    }
    let [a, b] = words::<2>(&mut state.guest, from)?.map(real);
    let [c, d] = words::<2>(&mut state.guest, to)?.map(real);
    let line = Line::from_points([Point { x: a, y: b }, Point { x: c, y: d }], [first.0, last.0], wrap.0);
    give_line(state, line, out)
}

/// 長方形 `rect` を `slant` (角と、長方形に合わせるか) で塗る線のグラデーションを作る。数は `real` で読む。
fn slanted(mut state: State<'_>, (rect, out): (Va, Va), real: fn(u32) -> Real, (slant, colors, wrap): (Option<(Real, bool)>, [u32; 2], u32)) -> Result<Answer, Halt> {
    if let Some(status) = refused(state.running, &[out]) {
        return Ok(answer(status));
    }
    if rect.get() == 0 || !wraps(wrap) {
        return Ok(answer(Status::InvalidParameter));
    }
    let rect = words::<4>(&mut state.guest, rect)?.map(real);
    let line = slant.and_then(|slant| Line::angled(rect, slant, colors, wrap));
    give_line(state, line, out)
}

/// `GdipCreateLineBrush(始めの点, 終わりの点, 始めの色, 終わりの色, 塗り方, 出力先)`。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut`、点が読めないか書けなければ access violation
/// - 後: 起きていなければ GdiplusNotInitialized、どれかが NULL か塗り方が 4 なら InvalidParameter で出力先に触れない。二点が近いか行列が作れなければ NULL を書いて OutOfMemory、他はポインタを書いて Ok @test(sake_gdiplus_core::brush::calls::tests::a_line_brush_is_made_as_the_rules_say)
pub fn create_line_brush(state: State<'_>, args: (Va, Va, Color, Color, EnumNumber, Va)) -> Result<Answer, Halt> {
    between(state, args, Real::from_bits)
}

/// `GdipCreateLineBrushI(整数の始めの点, 整数の終わりの点, 始めの色, 終わりの色, 塗り方, 出力先)`。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut`、点が読めないか書けなければ access violation
/// - 後: 起きていなければ GdiplusNotInitialized、どれかが NULL か塗り方が 4 なら InvalidParameter で出力先に触れない。二点が近いか行列が作れなければ NULL を書いて OutOfMemory、他はポインタを書いて Ok @test(sake_gdiplus_core::brush::calls::tests::a_line_brush_is_made_as_the_rules_say)
pub fn create_line_brush_i(state: State<'_>, args: (Va, Va, Color, Color, EnumNumber, Va)) -> Result<Answer, Halt> {
    between(state, args, whole)
}

/// `GdipCreateLineBrushFromRect(長方形, 始めの色, 終わりの色, 形, 塗り方, 出力先)`。角は形の番号の [`mode_angle`] で、番号が 0 から 3 でなければ角が無い。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut`、長方形が読めないか書けなければ access violation
/// - 後: 起きていなければ GdiplusNotInitialized、長方形か出力先が NULL か塗り方が 4 なら InvalidParameter で出力先に触れない。角が無いか長方形が潰れていれば NULL を書いて OutOfMemory、他はポインタを書いて Ok @test(sake_gdiplus_core::brush::calls::tests::a_line_brush_is_made_as_the_rules_say)
pub fn create_line_brush_from_rect(state: State<'_>, (rect, first, last, mode, wrap, out): (Va, Color, Color, EnumNumber, EnumNumber, Va)) -> Result<Answer, Halt> {
    slanted(state, (rect, out), Real::from_bits, (mode_angle(mode.0).map(|angle| (angle, true)), [first.0, last.0], wrap.0))
}

/// `GdipCreateLineBrushFromRectWithAngle(長方形, 始めの色, 終わりの色, 角, 長方形に合わせるか, 塗り方, 出力先)`。合わせるかは 0 の他の全ての値で真。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut`、長方形が読めないか書けなければ access violation
/// - 後: 起きていなければ GdiplusNotInitialized、長方形か出力先が NULL か塗り方が 4 なら InvalidParameter で出力先に触れない。角が無いか長方形が潰れていれば NULL を書いて OutOfMemory、他はポインタを書いて Ok @test(sake_gdiplus_core::brush::calls::tests::a_line_brush_is_made_as_the_rules_say)
pub fn create_line_brush_from_rect_with_angle(state: State<'_>, (rect, first, last, angle, scalable, wrap, out): (Va, Color, Color, Real, Bool32, EnumNumber, Va)) -> Result<Answer, Halt> {
    slanted(state, (rect, out), Real::from_bits, (Some((angle, scalable.0 != 0)), [first.0, last.0], wrap.0))
}

/// `GdipCreateLineBrushFromRectI(整数の長方形, 始めの色, 終わりの色, 形, 塗り方, 出力先)`。角は形の番号の [`mode_angle`] で、番号が 0 から 3 でなければ角が無い。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut`、長方形が読めないか書けなければ access violation
/// - 後: 起きていなければ GdiplusNotInitialized、長方形か出力先が NULL か塗り方が 4 なら InvalidParameter で出力先に触れない。角が無いか長方形が潰れていれば NULL を書いて OutOfMemory、他はポインタを書いて Ok @test(sake_gdiplus_core::brush::calls::tests::a_line_brush_is_made_as_the_rules_say)
pub fn create_line_brush_from_rect_i(state: State<'_>, (rect, first, last, mode, wrap, out): (Va, Color, Color, EnumNumber, EnumNumber, Va)) -> Result<Answer, Halt> {
    slanted(state, (rect, out), whole, (mode_angle(mode.0).map(|angle| (angle, true)), [first.0, last.0], wrap.0))
}

/// `GdipCreateLineBrushFromRectWithAngleI(整数の長方形, 始めの色, 終わりの色, 角, 長方形に合わせるか, 塗り方, 出力先)`。合わせるかは 0 の他の全ての値で真。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut`、長方形が読めないか書けなければ access violation
/// - 後: 起きていなければ GdiplusNotInitialized、長方形か出力先が NULL か塗り方が 4 なら InvalidParameter で出力先に触れない。角が無いか長方形が潰れていれば NULL を書いて OutOfMemory、他はポインタを書いて Ok @test(sake_gdiplus_core::brush::calls::tests::a_line_brush_is_made_as_the_rules_say)
pub fn create_line_brush_from_rect_with_angle_i(state: State<'_>, (rect, first, last, angle, scalable, wrap, out): (Va, Color, Color, Real, Bool32, EnumNumber, Va)) -> Result<Answer, Halt> {
    slanted(state, (rect, out), whole, (Some((angle, scalable.0 != 0)), [first.0, last.0], wrap.0))
}

/// `GdipGetLineRect(筆, 四つの REAL の出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`、書けなければ access violation
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は長方形の x、y、幅、高さを書いて Ok @test(sake_gdiplus_core::brush::calls::tests::a_line_brush_keeps_what_it_was_given)
pub fn get_line_rect(mut state: State<'_>, (brush, out): (GpBrush, Va)) -> Result<Answer, Halt> {
    tell_kind(&mut state, brush.0, out, |line: &Line| line.rect.map(Real::bits))
}

/// `GdipGetLineRectI(筆, 四つの INT の出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`、書けなければ access violation
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は長方形を [`Real::to_int`] で丸めた数を書いて Ok @test(sake_gdiplus_core::brush::calls::tests::a_line_brush_keeps_what_it_was_given)
pub fn get_line_rect_i(mut state: State<'_>, (brush, out): (GpBrush, Va)) -> Result<Answer, Halt> {
    tell_kind(&mut state, brush.0, out, |line: &Line| line.rect.map(Real::to_int))
}

/// `GdipGetLineColors(筆, 二つの色の出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`、書けなければ access violation
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は始めと終わりの色 (ARGB)を書いて Ok @test(sake_gdiplus_core::brush::calls::tests::a_line_brush_keeps_what_it_was_given)
pub fn get_line_colors(mut state: State<'_>, (brush, out): (GpBrush, Va)) -> Result<Answer, Halt> {
    tell_kind(&mut state, brush.0, out, |line: &Line| line.colors)
}

/// `GdipGetLineGammaCorrection(筆, BOOL の出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`、書けなければ access violation
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は渡された BOOL のままを書いて Ok @test(sake_gdiplus_core::brush::calls::tests::a_line_brush_keeps_what_it_was_given)
pub fn get_line_gamma_correction(mut state: State<'_>, (brush, out): (GpBrush, Va)) -> Result<Answer, Halt> {
    tell_kind(&mut state, brush.0, out, |line: &Line| [line.gamma])
}

/// `GdipGetLineWrapMode(筆, INT の出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`、書けなければ access violation
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は塗り方の番号を書いて Ok @test(sake_gdiplus_core::brush::calls::tests::a_line_brush_keeps_what_it_was_given)
pub fn get_line_wrap_mode(mut state: State<'_>, (brush, out): (GpBrush, Va)) -> Result<Answer, Halt> {
    tell_kind(&mut state, brush.0, out, |line: &Line| [line.wrap])
}

/// `GdipGetLineBlendCount(筆, INT の出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`、書けなければ access violation
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は係数の並びの数 (色の並びを持つ筆ではその数)を書いて Ok @test(sake_gdiplus_core::brush::calls::tests::a_line_brush_keeps_what_it_was_given)
pub fn get_line_blend_count(mut state: State<'_>, out: (GpBrush, Va)) -> Result<Answer, Halt> {
    blend::tell_count::<Line>(&mut state, out, Blend::count)
}

/// `GdipGetLinePresetBlendCount(筆, INT の出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`、書けなければ access violation
/// - 後: 筆か出力先が NULL なら InvalidParameter、他は色の並びの数 (持たなければ 0)を書いて Ok @test(sake_gdiplus_core::brush::calls::tests::a_line_brush_keeps_what_it_was_given)
pub fn get_line_preset_blend_count(mut state: State<'_>, out: (GpBrush, Va)) -> Result<Answer, Halt> {
    blend::tell_count::<Line>(&mut state, out, colors_count)
}

/// `GdipGetLineBlend(筆, 係数の出力先, 位置の出力先, 数)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`、書けなければ access violation、色の並びの係数は `PresetFactors`、多すぎる数は `ManyPoints`
/// - 後: 引数が NULL か数が 0 以下なら InvalidParameter、他は混ぜ方の並びを書く。並びより短ければ InsufficientBuffer @test(sake_gdiplus_core::brush::calls::tests::a_line_brush_keeps_what_it_was_given)
pub fn get_line_blend(mut state: State<'_>, args: (GpBrush, Va, Va, DataLength)) -> Result<Answer, Halt> {
    blend::give::<Line>(&mut state, args, Pairs::of_factors)
}

/// `GdipGetLinePresetBlend(筆, 色の出力先, 位置の出力先, 数)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`、書けなければ access violation、色の並びの係数は `PresetFactors`、多すぎる数は `ManyPoints`
/// - 後: 引数が NULL か数が 0 以下なら InvalidParameter、他は混ぜ方の並びを書く。並びより短ければ InsufficientBuffer @test(sake_gdiplus_core::brush::calls::tests::a_line_brush_keeps_what_it_was_given)
pub fn get_line_preset_blend(mut state: State<'_>, args: (GpBrush, Va, Va, DataLength)) -> Result<Answer, Halt> {
    blend::give::<Line>(&mut state, args, Pairs::of_colors)
}

/// `GdipGetLineTransform(筆, 行列)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、他の種類の筆なら `AnotherBrush`、書けなければ access violation
/// - 後: 筆か行列が NULL なら InvalidParameter、他は行列の要素を替えて Ok @test(sake_gdiplus_core::brush::calls::tests::a_line_brush_keeps_what_it_was_given)
pub fn get_line_transform(mut state: State<'_>, handles: (GpBrush, GpMatrix)) -> Result<Answer, Halt> {
    turning::give_turn::<Line>(&mut state, handles)
}
