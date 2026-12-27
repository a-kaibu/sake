//! 線形グラデーションの筆を作る。

use super::*;

/// 線のグラデーション `line` のポインタを `out` へ書く。
///
/// # 契約
/// - 拒む: [`objects::give_object`] の拒むもの
/// - 後: `line` が `None` なら NULL を書いて OutOfMemory、他はポインタを書いて Ok。書けなければ access violation @test(sake::guests gdipline::the_default_host_matches_windows)
pub(super) fn give_line(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, line: Option<Line>, out: Va) -> Result<Reply, End> {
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
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (Va, Va, Color, Color, EnumNumber, Va), fn(u32) -> Real) -> Result<Reply, End>)]
pub(super) fn give_between(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (from, to, first, last, wrap, out): (Va, Va, Color, Color, EnumNumber, Va), real: fn(u32) -> Real) -> Result<Reply, End> {
    if let Some(status) = objects::refused_output(ctx, out) {
        return Ok(status.reply());
    }
    if from.get() == 0 || to.get() == 0 || !wraps(wrap.0) {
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
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (Va, Va), fn(u32) -> Real, (Option<(Real, bool)>, [u32; 2], u32)) -> Result<Reply, End>)]
pub(super) fn give_slanted(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (rect, out): (Va, Va), real: fn(u32) -> Real, (slant, colors, wrap): (Option<(Real, bool)>, [u32; 2], u32)) -> Result<Reply, End> {
    if let Some(status) = objects::refused_output(ctx, out) {
        return Ok(status.reply());
    }
    if rect.get() == 0 || !wraps(wrap) {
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
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, Va, Color, Color, EnumNumber, Va)) -> Result<Reply, End>)]
pub(super) fn create_line_brush(ctx: &mut Ctx<'_, '_, Gdiplus>, args: (Va, Va, Color, Color, EnumNumber, Va)) -> Result<Reply, End> {
    give_between(ctx, "GdipCreateLineBrush", args, Real::from_bits)
}

/// `GdipCreateLineBrushI(整数の始めの点, 整数の終わりの点, 始めの色, 終わりの色, 塗り方, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_between`] の拒むもの
/// - 後: [`give_between`] の答え。整数は最も近い REAL に直してから計算する @test(sake::guests gdipline::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, Va, Color, Color, EnumNumber, Va)) -> Result<Reply, End>)]
pub(super) fn create_line_brush_i(ctx: &mut Ctx<'_, '_, Gdiplus>, args: (Va, Va, Color, Color, EnumNumber, Va)) -> Result<Reply, End> {
    give_between(ctx, "GdipCreateLineBrushI", args, whole)
}

/// `GdipCreateLineBrushFromRect(長方形, 始めの色, 終わりの色, 形, 塗り方, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_line`] の拒むもの
/// - 後: [`give_line`] の答えで、角は形の番号の [`mode_angle`]。番号が 0 から 3 でなければ NULL を書いて OutOfMemory @test(sake::guests gdipline::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, Color, Color, EnumNumber, EnumNumber, Va)) -> Result<Reply, End>)]
pub(super) fn create_line_brush_from_rect(ctx: &mut Ctx<'_, '_, Gdiplus>, (rect, first, last, mode, wrap, out): (Va, Color, Color, EnumNumber, EnumNumber, Va)) -> Result<Reply, End> {
    give_slanted(ctx, "GdipCreateLineBrushFromRect", (rect, out), Real::from_bits, (mode_angle(mode.0).map(|angle| (angle, true)), [first.0, last.0], wrap.0))
}

/// `GdipCreateLineBrushFromRectI(整数の長方形, 始めの色, 終わりの色, 形, 塗り方, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_line`] の拒むもの
/// - 後: [`give_line`] の答えで、角は形の番号の [`mode_angle`]。番号が 0 から 3 でなければ NULL を書いて OutOfMemory @test(sake::guests gdipline::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, Color, Color, EnumNumber, EnumNumber, Va)) -> Result<Reply, End>)]
pub(super) fn create_line_brush_from_rect_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (rect, first, last, mode, wrap, out): (Va, Color, Color, EnumNumber, EnumNumber, Va)) -> Result<Reply, End> {
    give_slanted(ctx, "GdipCreateLineBrushFromRectI", (rect, out), whole, (mode_angle(mode.0).map(|angle| (angle, true)), [first.0, last.0], wrap.0))
}

/// `GdipCreateLineBrushFromRectWithAngle(長方形, 始めの色, 終わりの色, 角, 長方形に合わせるか, 塗り方, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_line`] の拒むもの
/// - 後: [`give_slanted`] の答え。合わせるかは 0 の他の全ての値で真 @test(sake::guests gdipline::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, Color, Color, Real, Bool32, EnumNumber, Va)) -> Result<Reply, End>)]
pub(super) fn create_line_brush_from_rect_with_angle(ctx: &mut Ctx<'_, '_, Gdiplus>, (rect, first, last, angle, scalable, wrap, out): (Va, Color, Color, Real, Bool32, EnumNumber, Va)) -> Result<Reply, End> {
    give_slanted(ctx, "GdipCreateLineBrushFromRectWithAngle", (rect, out), Real::from_bits, (Some((angle, scalable.0 != 0)), [first.0, last.0], wrap.0))
}

/// `GdipCreateLineBrushFromRectWithAngleI(整数の長方形, 始めの色, 終わりの色, 角, 長方形に合わせるか, 塗り方, 出力先)`。
///
/// # 契約
/// - 拒む: [`give_line`] の拒むもの
/// - 後: [`give_slanted`] の答え。合わせるかは 0 の他の全ての値で真 @test(sake::guests gdipline::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Va, Color, Color, Real, Bool32, EnumNumber, Va)) -> Result<Reply, End>)]
pub(super) fn create_line_brush_from_rect_with_angle_i(ctx: &mut Ctx<'_, '_, Gdiplus>, (rect, first, last, angle, scalable, wrap, out): (Va, Color, Color, Real, Bool32, EnumNumber, Va)) -> Result<Reply, End> {
    give_slanted(ctx, "GdipCreateLineBrushFromRectWithAngleI", (rect, out), whole, (Some((angle, scalable.0 != 0)), [first.0, last.0], wrap.0))
}
