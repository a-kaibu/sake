//! GDI+ の線のグラデーションの筆 (GpLineGradient) の 29 個の関数。
//!
//! 作る計算は [`rules`] に、他の種類の筆と共通の部分は `kind`・`blend`・`turning` にある。どの関数も最後のエラーを変えない (guest/gdipline.golden)。

mod rules;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api};
use crate::win::args::{Bool32, Color, DataLength, EnumNumber, GpBrush, GpMatrix};
use crate::win::ctx::Ctx;
use crate::win::env::abi;
use crate::win::gdiplus::Gdiplus;
use crate::win::gdiplus::brush::Brush;
use crate::win::gdiplus::brush::blend::{Blend, Blended, Pairs, give_blend, replace_blend, reshape_blend, tell_count};
use crate::win::gdiplus::brush::kind::{change_kind, tell_kind};
use crate::win::gdiplus::brush::turning::{Turning, give_turn, multiply_turn, set_turn, straighten_brush, turn_brush};
use crate::win::gdiplus::matrix::Matrix;
use crate::win::gdiplus::objects::{self, Point, whole};
use crate::win::real::Real;
use crate::win::gdiplus::status::Status;

pub(in crate::win) use self::rules::Line;

/// 線のグラデーションの筆の関数。
pub static APIS: [Api; 29] = [
    api!(Gdiplus, "GdipCreateLineBrush", typed create_line_brush),
    api!(Gdiplus, "GdipCreateLineBrushFromRect", typed create_line_brush_from_rect),
    api!(Gdiplus, "GdipCreateLineBrushFromRectI", typed create_line_brush_from_rect_i),
    api!(Gdiplus, "GdipCreateLineBrushFromRectWithAngle", typed create_line_brush_from_rect_with_angle),
    api!(Gdiplus, "GdipCreateLineBrushFromRectWithAngleI", typed create_line_brush_from_rect_with_angle_i),
    api!(Gdiplus, "GdipCreateLineBrushI", typed create_line_brush_i),
    api!(Gdiplus, "GdipGetLineBlend", typed get_line_blend),
    api!(Gdiplus, "GdipGetLineBlendCount", typed get_line_blend_count),
    api!(Gdiplus, "GdipGetLineColors", typed get_line_colors),
    api!(Gdiplus, "GdipGetLineGammaCorrection", typed get_line_gamma_correction),
    api!(Gdiplus, "GdipGetLinePresetBlend", typed get_line_preset_blend),
    api!(Gdiplus, "GdipGetLinePresetBlendCount", typed get_line_preset_blend_count),
    api!(Gdiplus, "GdipGetLineRect", typed get_line_rect),
    api!(Gdiplus, "GdipGetLineRectI", typed get_line_rect_i),
    api!(Gdiplus, "GdipGetLineTransform", typed get_line_transform),
    api!(Gdiplus, "GdipGetLineWrapMode", typed get_line_wrap_mode),
    api!(Gdiplus, "GdipMultiplyLineTransform", typed multiply_line_transform),
    api!(Gdiplus, "GdipResetLineTransform", typed reset_line_transform),
    api!(Gdiplus, "GdipRotateLineTransform", typed rotate_line_transform),
    api!(Gdiplus, "GdipScaleLineTransform", typed scale_line_transform),
    api!(Gdiplus, "GdipSetLineBlend", typed set_line_blend),
    api!(Gdiplus, "GdipSetLineColors", typed set_line_colors),
    api!(Gdiplus, "GdipSetLineGammaCorrection", typed set_line_gamma_correction),
    api!(Gdiplus, "GdipSetLineLinearBlend", typed set_line_linear_blend),
    api!(Gdiplus, "GdipSetLinePresetBlend", typed set_line_preset_blend),
    api!(Gdiplus, "GdipSetLineSigmaBlend", typed set_line_sigma_blend),
    api!(Gdiplus, "GdipSetLineTransform", typed set_line_transform),
    api!(Gdiplus, "GdipSetLineWrapMode", typed set_line_wrap_mode),
    api!(Gdiplus, "GdipTranslateLineTransform", typed translate_line_transform),
];

impl Turning for Line {
    fn turned(&mut self) -> &mut Matrix {
        &mut self.matrix
    }
}

impl Blended for Line {
    fn blend(&self) -> &Blend {
        &self.blend
    }

    fn set_blend(&mut self, blend: Blend) {
        self.blend = blend;
    }
}

/// 線のグラデーション `line` のポインタを `out` へ書く。
///
/// # 契約
/// - 拒む: [`objects::give_object`] の拒むもの
/// - 後: `line` が `None` なら NULL を書いて OutOfMemory、他はポインタを書いて Ok。書けなければ access violation @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ポインタを書く途中で止まる
fn give_line(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, line: Option<Line>, out: Va) -> Result<Reply, End> {
    match line {
        Some(line) => objects::give_object(ctx, api, Brush::Line(line), out),
        None => objects::give_nothing(ctx, Status::OutOfMemory, out),
    }
}

/// 二点の間の線のグラデーションを作り、ポインタを出力先へ書く。引数は (始めの点, 終わりの点, 始めの色, 終わりの色, 塗り方, 出力先) で、数は `real` で読む。
///
/// # 契約
/// - 拒む: [`give_line`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、どれかが NULL か塗り方が 4 なら InvalidParameter で出力先に触れない。二点が近いか行列が作れなければ NULL を書いて OutOfMemory、他はポインタを書いて Ok。点を読めなければ access violation @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ポインタを書く途中で止まる
///
/// 篩型で絞らない: 引数はゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (Va, Va, Color, Color, EnumNumber, Va), fn(u32) -> Real) -> Result<Reply, End>)]
fn give_between(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (from, to, first, last, wrap, out): (Va, Va, Color, Color, EnumNumber, Va), real: fn(u32) -> Real) -> Result<Reply, End> {
    if let Some(status) = objects::refused_output(ctx, out) {
        return Ok(status.reply());
    }
    if from.get() == 0 || to.get() == 0 || !rules::wraps(wrap.0) {
        return Ok(Status::InvalidParameter.reply());
    }
    let read = abi::batch(ctx.process(), ctx.env(), |memory| {
        Ok([memory.read_u32(from)?, memory.read_u32(from.wrapping_add(4))?, memory.read_u32(to)?, memory.read_u32(to.wrapping_add(4))?])
    })?;
    let [a, b, c, d] = match ctx.or_raise(read) {
        Ok(words) => words.map(real),
        Err(reply) => return Ok(reply),
    };
    give_line(ctx, api, Line::from_points([Point { x: a, y: b }, Point { x: c, y: d }], [first.0, last.0], wrap.0), out)
}

/// 長方形 `rect` を `slant` (角と、長方形に合わせるか) で塗る線のグラデーションを作り、ポインタを `out` へ書く。数は `real` で読む。
///
/// # 契約
/// - 拒む: [`give_line`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、長方形か出力先が NULL か塗り方が 4 なら InvalidParameter で出力先に触れない。`slant` が `None` か長方形が潰れていれば NULL を書いて OutOfMemory、他はポインタを書いて Ok。長方形を読めなければ access violation @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ポインタを書く途中で止まる
///
/// 篩型で絞らない: 引数はゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (Va, Va), fn(u32) -> Real, (Option<(Real, bool)>, [u32; 2], u32)) -> Result<Reply, End>)]
fn give_slanted(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (rect, out): (Va, Va), real: fn(u32) -> Real, (slant, colors, wrap): (Option<(Real, bool)>, [u32; 2], u32)) -> Result<Reply, End> {
    if let Some(status) = objects::refused_output(ctx, out) {
        return Ok(status.reply());
    }
    if rect.get() == 0 || !rules::wraps(wrap) {
        return Ok(Status::InvalidParameter.reply());
    }
    let rect = match ctx.read_or_raise::<[u32; 4]>(rect)? {
        Ok(rect) => rect.map(real),
        Err(reply) => return Ok(reply),
    };
    give_line(ctx, api, slant.and_then(|slant| Line::angled(rect, slant, colors, wrap)), out)
}

/// `GdipCreateLineBrush(始めの点, 終わりの点, 始めの色, 終わりの色, 塗り方, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_between`] の拒むもの
/// - 後: [`give_between`] の答え @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, Va, Color, Color, EnumNumber, Va)) -> Result<Reply, End>)]
fn create_line_brush(ctx: &mut Ctx<'_, '_, Gdiplus>, args: (Va, Va, Color, Color, EnumNumber, Va)) -> Result<Reply, End> {
    give_between(ctx, "GdipCreateLineBrush", args, Real::from_bits)
}

/// `GdipCreateLineBrushI(整数の始めの点, 整数の終わりの点, 始めの色, 終わりの色, 塗り方, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_between`] の拒むもの
/// - 後: [`give_between`] の答え。整数は最も近い REAL に直してから計算する @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, Va, Color, Color, EnumNumber, Va)) -> Result<Reply, End>)]
fn create_line_brush_i(ctx: &mut Ctx<'_, '_, Gdiplus>, args: (Va, Va, Color, Color, EnumNumber, Va)) -> Result<Reply, End> {
    give_between(ctx, "GdipCreateLineBrushI", args, whole)
}

/// `GdipCreateLineBrushFromRect(長方形, 始めの色, 終わりの色, 形, 塗り方, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_line`] の拒むもの
/// - 後: [`give_line`] の答えで、角は形の番号の [`mode_angle`]。番号が 0 から 3 でなければ NULL を書いて OutOfMemory @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, Color, Color, EnumNumber, EnumNumber, Va)) -> Result<Reply, End>)]
fn create_line_brush_from_rect(ctx: &mut Ctx<'_, '_, Gdiplus>, (rect, first, last, mode, wrap, out): (Va, Color, Color, EnumNumber, EnumNumber, Va)) -> Result<Reply, End> {
    give_slanted(ctx, "GdipCreateLineBrushFromRect", (rect, out), Real::from_bits, (rules::mode_angle(mode.0).map(|angle| (angle, true)), [first.0, last.0], wrap.0))
}

/// `GdipCreateLineBrushFromRectI(整数の長方形, 始めの色, 終わりの色, 形, 塗り方, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_line`] の拒むもの
/// - 後: [`give_line`] の答えで、角は形の番号の [`mode_angle`]。番号が 0 から 3 でなければ NULL を書いて OutOfMemory @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, Color, Color, EnumNumber, EnumNumber, Va)) -> Result<Reply, End>)]
fn create_line_brush_from_rect_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (rect, first, last, mode, wrap, out): (Va, Color, Color, EnumNumber, EnumNumber, Va)) -> Result<Reply, End> {
    give_slanted(ctx, "GdipCreateLineBrushFromRectI", (rect, out), whole, (rules::mode_angle(mode.0).map(|angle| (angle, true)), [first.0, last.0], wrap.0))
}

/// `GdipCreateLineBrushFromRectWithAngle(長方形, 始めの色, 終わりの色, 角, 長方形に合わせるか, 塗り方, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_line`] の拒むもの
/// - 後: [`give_slanted`] の答え。合わせるかは 0 の他の全ての値で真 @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, Color, Color, Real, Bool32, EnumNumber, Va)) -> Result<Reply, End>)]
fn create_line_brush_from_rect_with_angle(ctx: &mut Ctx<'_, '_, Gdiplus>, (rect, first, last, angle, scalable, wrap, out): (Va, Color, Color, Real, Bool32, EnumNumber, Va)) -> Result<Reply, End> {
    give_slanted(ctx, "GdipCreateLineBrushFromRectWithAngle", (rect, out), Real::from_bits, (Some((angle, scalable.0 != 0)), [first.0, last.0], wrap.0))
}

/// `GdipCreateLineBrushFromRectWithAngleI(整数の長方形, 始めの色, 終わりの色, 角, 長方形に合わせるか, 塗り方, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_line`] の拒むもの
/// - 後: [`give_slanted`] の答え。合わせるかは 0 の他の全ての値で真 @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, Color, Color, Real, Bool32, EnumNumber, Va)) -> Result<Reply, End>)]
fn create_line_brush_from_rect_with_angle_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (rect, first, last, angle, scalable, wrap, out): (Va, Color, Color, Real, Bool32, EnumNumber, Va)) -> Result<Reply, End> {
    give_slanted(ctx, "GdipCreateLineBrushFromRectWithAngleI", (rect, out), whole, (Some((angle, scalable.0 != 0)), [first.0, last.0], wrap.0))
}

/// `GdipGetLineRect(筆, 四つの REAL の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_kind`] の拒むもの
/// - 後: [`tell_kind`] の答えで、長方形の x、y、幅、高さ @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
fn get_line_rect(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_kind(ctx, "GdipGetLineRect", brush.0, out, |line: &Line| line.rect.map(Real::bits))
}

/// `GdipGetLineRectI(筆, 四つの INT の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_kind`] の拒むもの
/// - 後: [`tell_kind`] の答えで、長方形の x、y、幅、高さを [`Real::to_int`] で丸めた数 @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
fn get_line_rect_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_kind(ctx, "GdipGetLineRectI", brush.0, out, |line: &Line| line.rect.map(Real::to_int))
}

/// `GdipGetLineColors(筆, 二つの色の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_kind`] の拒むもの
/// - 後: [`tell_kind`] の答えで、始めと終わりの色 (ARGB) @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
fn get_line_colors(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_kind(ctx, "GdipGetLineColors", brush.0, out, |line: &Line| line.colors)
}

/// `GdipGetLineGammaCorrection(筆, BOOL の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_kind`] の拒むもの
/// - 後: [`tell_kind`] の答えで、渡された BOOL のまま @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
fn get_line_gamma_correction(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_kind(ctx, "GdipGetLineGammaCorrection", brush.0, out, |line: &Line| [line.gamma])
}

/// `GdipGetLineWrapMode(筆, INT の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_kind`] の拒むもの
/// - 後: [`tell_kind`] の答えで、塗り方の番号 @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
fn get_line_wrap_mode(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_kind(ctx, "GdipGetLineWrapMode", brush.0, out, |line: &Line| [line.wrap])
}

/// `GdipGetLineBlendCount(筆, INT の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_count`] の拒むもの
/// - 後: [`tell_count`] の答えで、係数の並びの数。色の並びを持つ筆ではその数 @test(sake::guests gdipblend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
fn get_line_blend_count(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_count::<Line>(ctx, "GdipGetLineBlendCount", (brush.0, out), Blend::count)
}

/// `GdipGetLinePresetBlendCount(筆, INT の出力先)`。
///
/// # 契約
/// - 拒む: [`tell_count`] の拒むもの
/// - 後: [`tell_count`] の答えで、色の並びの数。持たなければ 0 @test(sake::guests gdipblend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va)) -> Result<Reply, End>)]
fn get_line_preset_blend_count(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, out): (GpBrush, Va)) -> Result<Reply, End> {
    tell_count::<Line>(ctx, "GdipGetLinePresetBlendCount", (brush.0, out), |blend| blend.colors().map_or(0, <[_]>::len))
}

/// `GdipSetLineColors(筆, 始めの色, 終わりの色)`。
///
/// # 契約
/// - 拒む: [`change_kind`] の拒むもの
/// - 後: [`change_kind`] の答えで、二つの色を替える @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Color, Color)) -> Result<Reply, End>)]
fn set_line_colors(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, first, last): (GpBrush, Color, Color)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Bool32)) -> Result<Reply, End>)]
fn set_line_gamma_correction(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, gamma): (GpBrush, Bool32)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, EnumNumber)) -> Result<Reply, End>)]
fn set_line_wrap_mode(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, wrap): (GpBrush, EnumNumber)) -> Result<Reply, End> {
    change_kind(ctx, "GdipSetLineWrapMode", brush.0, |line: &mut Line| line.rewrap(wrap.0))
}

/// `GdipSetLineLinearBlend(筆, 頂の場所, 高さ)`。
///
/// # 契約
/// - 拒む: [`reshape_blend`] の拒むもの
/// - 後: [`reshape_blend`] の答えで、混ぜ方を [`Blend::triangle`] に替える @test(sake::guests gdipblend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Real, Real)) -> Result<Reply, End>)]
fn set_line_linear_blend(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, focus, scale): (GpBrush, Real, Real)) -> Result<Reply, End> {
    reshape_blend::<Line>(ctx, "GdipSetLineLinearBlend", brush.0, Blend::triangle(focus, scale))
}

/// `GdipSetLineSigmaBlend(筆, 頂の場所, 高さ)`。
///
/// # 契約
/// - 拒む: [`reshape_blend`] の拒むもの
/// - 後: [`reshape_blend`] の答えで、混ぜ方を [`Blend::sigma`] に替える @test(sake::guests gdipblend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Real, Real)) -> Result<Reply, End>)]
fn set_line_sigma_blend(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, focus, scale): (GpBrush, Real, Real)) -> Result<Reply, End> {
    reshape_blend::<Line>(ctx, "GdipSetLineSigmaBlend", brush.0, Blend::sigma(focus, scale))
}

/// `GdipResetLineTransform(筆)`。
///
/// # 契約
/// - 拒む: [`straighten_brush`] の拒むもの
/// - 後: [`straighten_brush`] の答え @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush,)) -> Result<Reply, End>)]
fn reset_line_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush,): (GpBrush,)) -> Result<Reply, End> {
    straighten_brush::<Line>(ctx, "GdipResetLineTransform", brush.0)
}

/// `GdipTranslateLineTransform(筆, x, y, 順)`。
///
/// # 契約
/// - 拒む: [`turn_brush`] の拒むもの
/// - 後: [`turn_brush`] の答えで、移動を掛ける @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Real, Real, EnumNumber)) -> Result<Reply, End>)]
fn translate_line_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, x, y, order): (GpBrush, Real, Real, EnumNumber)) -> Result<Reply, End> {
    turn_brush::<Line, _>(ctx, "GdipTranslateLineTransform", (brush.0, order.0), |matrix, order| matrix.translated(x, y, order))
}

/// `GdipScaleLineTransform(筆, x, y, 順)`。
///
/// # 契約
/// - 拒む: [`turn_brush`] の拒むもの
/// - 後: [`turn_brush`] の答えで、倍率を掛ける @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Real, Real, EnumNumber)) -> Result<Reply, End>)]
fn scale_line_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, x, y, order): (GpBrush, Real, Real, EnumNumber)) -> Result<Reply, End> {
    turn_brush::<Line, _>(ctx, "GdipScaleLineTransform", (brush.0, order.0), |matrix, order| matrix.scaled(x, y, order))
}

/// `GdipRotateLineTransform(筆, 角, 順)`。
///
/// # 契約
/// - 拒む: [`turn_brush`] の拒むもの
/// - 後: [`turn_brush`] の答えで、回転を掛ける @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Real, EnumNumber)) -> Result<Reply, End>)]
fn rotate_line_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, angle, order): (GpBrush, Real, EnumNumber)) -> Result<Reply, End> {
    turn_brush::<Line, _>(ctx, "GdipRotateLineTransform", (brush.0, order.0), |matrix, order| matrix.rotated(angle, order))
}

/// `GdipSetLineBlend(筆, 係数, 位置, 数)`。
///
/// # 契約
/// - 拒む: [`replace_blend`] の拒むもの
/// - 後: 位置が NULL なら InvalidParameter、他は [`replace_blend`] の答えで、混ぜ方を [`Blend::of_factor_words`] に替える @test(sake::guests gdipblend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 並びを読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va, Va, DataLength)) -> Result<Reply, End>)]
fn set_line_blend(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, values, places, count): (GpBrush, Va, Va, DataLength)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 並びを読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va, Va, DataLength)) -> Result<Reply, End>)]
fn set_line_preset_blend(ctx: &mut Ctx<'_, '_, Gdiplus>, (brush, values, places, count): (GpBrush, Va, Va, DataLength)) -> Result<Reply, End> {
    if places.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    replace_blend::<Line, _>(ctx, "GdipSetLinePresetBlend", (brush, values, places, count), Blend::of_colors)
}

/// `GdipGetLineBlend(筆, 係数の出力先, 位置の出力先, 数)`。
///
/// # 契約
/// - 拒む: [`give_blend`] の拒むもの
/// - 後: [`give_blend`] の答えで、[`Pairs::of_factors`] を書く @test(sake::guests gdipblend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va, Va, DataLength)) -> Result<Reply, End>)]
fn get_line_blend(ctx: &mut Ctx<'_, '_, Gdiplus>, out: (GpBrush, Va, Va, DataLength)) -> Result<Reply, End> {
    give_blend::<Line>(ctx, "GdipGetLineBlend", out, Pairs::of_factors)
}

/// `GdipGetLinePresetBlend(筆, 色の出力先, 位置の出力先, 数)`。
///
/// # 契約
/// - 拒む: [`give_blend`] の拒むもの
/// - 後: [`give_blend`] の答えで、[`Pairs::of_colors`] を書く @test(sake::guests gdipblend::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, Va, Va, DataLength)) -> Result<Reply, End>)]
fn get_line_preset_blend(ctx: &mut Ctx<'_, '_, Gdiplus>, out: (GpBrush, Va, Va, DataLength)) -> Result<Reply, End> {
    give_blend::<Line>(ctx, "GdipGetLinePresetBlend", out, Pairs::of_colors)
}

/// `GdipGetLineTransform(筆, 行列)`。
///
/// # 契約
/// - 拒む: [`give_turn`] の拒むもの
/// - 後: [`give_turn`] の答え @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, GpMatrix)) -> Result<Reply, End>)]
fn get_line_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, handles: (GpBrush, GpMatrix)) -> Result<Reply, End> {
    give_turn::<Line>(ctx, "GdipGetLineTransform", handles)
}

/// `GdipSetLineTransform(筆, 行列)`。
///
/// # 契約
/// - 拒む: [`set_turn`] の拒むもの
/// - 後: [`set_turn`] の答えで、筆の行列を渡された行列に替える @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, GpMatrix)) -> Result<Reply, End>)]
fn set_line_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, handles: (GpBrush, GpMatrix)) -> Result<Reply, End> {
    set_turn::<Line, _>(ctx, "GdipSetLineTransform", handles, |_, by| *by)
}

/// `GdipMultiplyLineTransform(筆, 行列, 順)`。
///
/// # 契約
/// - 拒む: [`multiply_turn`] の拒むもの
/// - 後: [`multiply_turn`] の答え @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpBrush, GpMatrix, EnumNumber)) -> Result<Reply, End>)]
fn multiply_line_transform(ctx: &mut Ctx<'_, '_, Gdiplus>, args: (GpBrush, GpMatrix, EnumNumber)) -> Result<Reply, End> {
    multiply_turn::<Line>(ctx, "GdipMultiplyLineTransform", args)
}
