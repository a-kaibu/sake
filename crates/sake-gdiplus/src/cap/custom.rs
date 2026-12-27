//! 自作の線の端の関数。

use super::*;

/// `GdipCreateCustomLineCap(塗りの道, 線の道, 底の端, 底の引っ込み, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、番号が尽きれば `End`
/// - 後: 起きていなければ GdiplusNotInitialized、出力先か両方の道が NULL なら InvalidParameter で出力先に触れない。他は [`rules::fits`] が拒めば NULL を書いてその状態、拒まなければ新しい線の端のポインタを書いて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpPath, GpPath, EnumNumber, Real, Va)) -> Result<Reply, End>)]
pub(super) fn create_custom_line_cap(ctx: &mut Ctx<'_, '_, Gdiplus>, (fill, stroke, base, inset, out): (GpPath, GpPath, EnumNumber, Real, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCreateCustomLineCap";
    if let Some(status) = objects::refused_output(ctx, out) {
        return Ok(status.reply());
    }
    if fill.0 == 0 && stroke.0 == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let (fill, stroke) = (path_or_none(ctx, API, fill.0)?, path_or_none(ctx, API, stroke.0)?);
    match fits(&fill, &stroke) {
        Ok(()) => objects::give_object(ctx, API, Cap::plain(base.0, inset), out),
        Err(status) => objects::give_nothing(ctx, status, out),
    }
}

/// `GdipCreateAdjustableArrowCap(高さ, 幅, 塗るか, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::give_object`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter、他は中の切れ込みが 0 の矢じり ([`Cap::arrow`]) のポインタを書いて Ok。塗りの長さは確かめない @test(sake::guests gdipcap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Real, Real, Bool32, Va)) -> Result<Reply, End>)]
pub(super) fn create_adjustable_arrow_cap(ctx: &mut Ctx<'_, '_, Gdiplus>, (height, width, filled, out): (Real, Real, Bool32, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCreateAdjustableArrowCap";
    match objects::refused_output(ctx, out) {
        Some(status) => Ok(status.reply()),
        None => objects::give_object(ctx, API, Cap::arrow(Arrow { height, width, middle: Real::ZERO, filled: filled.0 }), out),
    }
}

/// `GdipCloneCustomLineCap(端, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、番号が尽きれば `End`
/// - 後: 端が NULL なら InvalidParameter。塗る矢じりの塗りの長さが 2^-23 より小さければ NULL を書いて NotImplemented、他は同じ新しい端 ([`Cap::copied`]) のポインタを書いて Ok。出力先は NULL でも確かめずに書く (access violation) @test(sake::guests gdipcap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, Va)) -> Result<Reply, End>)]
pub(super) fn clone_custom_line_cap(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, out): (GpCap, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCloneCustomLineCap";
    let cap = match objects::held_object::<Cap>(ctx, API, cap.0)? {
        Ok(cap) => cap,
        Err(status) => return Ok(status.reply()),
    };
    match cap.copied() {
        Some(copy) => objects::give_object(ctx, API, copy, out),
        None => objects::give_nothing(ctx, Status::NotImplemented, out),
    }
}

/// `GdipDeleteCustomLineCap(端)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 端が NULL なら InvalidParameter、他は端を消して Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap,)) -> Result<Reply, End>)]
pub(super) fn delete_custom_line_cap(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap,): (GpCap,)) -> Result<Reply, End> {
    objects::discard_object::<Cap>(ctx, "GdipDeleteCustomLineCap", cap.0)
}

/// `GdipGetCustomLineCapType(端, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 端か出力先が NULL なら InvalidParameter、他は種類の番号 (道から作った端は 0、矢じりは 1)を書いて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, Va)) -> Result<Reply, End>)]
pub(super) fn get_custom_line_cap_type(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, out): (GpCap, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetCustomLineCapType", cap.0, out, |cap: &Cap| Ok(cap.shape.kind()))
}

/// `GdipGetCustomLineCapBaseCap(端, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 端か出力先が NULL なら InvalidParameter、他は底の端の番号を書いて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, Va)) -> Result<Reply, End>)]
pub(super) fn get_custom_line_cap_base_cap(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, out): (GpCap, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetCustomLineCapBaseCap", cap.0, out, |cap: &Cap| Ok(cap.base.number()))
}

/// `GdipGetCustomLineCapBaseInset(端, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 端か出力先が NULL なら InvalidParameter、他は底の引っ込みを書いて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, Va)) -> Result<Reply, End>)]
pub(super) fn get_custom_line_cap_base_inset(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, out): (GpCap, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetCustomLineCapBaseInset", cap.0, out, |cap: &Cap| Ok(cap.inset.bits()))
}

/// `GdipGetCustomLineCapWidthScale(端, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 端か出力先が NULL なら InvalidParameter、他は幅の倍率を書いて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, Va)) -> Result<Reply, End>)]
pub(super) fn get_custom_line_cap_width_scale(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, out): (GpCap, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetCustomLineCapWidthScale", cap.0, out, |cap: &Cap| Ok(cap.scale.bits()))
}

/// `GdipGetCustomLineCapStrokeJoin(端, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 端か出力先が NULL なら InvalidParameter、他は線のつなぎの番号を書いて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, Va)) -> Result<Reply, End>)]
pub(super) fn get_custom_line_cap_stroke_join(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, out): (GpCap, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetCustomLineCapStrokeJoin", cap.0, out, |cap: &Cap| Ok(cap.join))
}

/// `GdipGetCustomLineCapStrokeCaps(端, 始まりの出力先, 終わりの出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: どれかが NULL なら InvalidParameter でどちらの出力先にも触れない。他は線の始まりと終わりの端の番号を書いて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_custom_line_cap_stroke_caps(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, start, end): (GpCap, Va, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetCustomLineCapStrokeCaps";
    if start.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let cap = match objects::held_for_output::<Cap>(ctx, API, cap.0, end)? {
        Ok(cap) => cap,
        Err(status) => return Ok(status.reply()),
    };
    for (out, line) in [(start, cap.start), (end, cap.end)] {
        if let Err(reply) = ctx.write_or_raise(out, &line.number().to_le_bytes())? {
            return Ok(reply);
        }
    }
    Ok(Status::Ok.reply())
}

/// `GdipSetCustomLineCapBaseCap(端, 底の端)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 端が NULL か底の端の番号が 0 から 3 でなければ InvalidParameter で変えない。他は替えて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn set_custom_line_cap_base_cap(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, base): (GpCap, EnumNumber)) -> Result<Reply, End> {
    const API: &str = "GdipSetCustomLineCapBaseCap";
    match objects::held_mut::<Cap>(ctx, API, cap.0)? {
        Ok(cap) => {
            let Some(base) = LineCap::of(base.0) else { return Ok(Status::InvalidParameter.reply()) };
            cap.base = base;
            Ok(Status::Ok.reply())
        }
        Err(status) => Ok(status.reply()),
    }
}

/// `GdipSetCustomLineCapStrokeCaps(端, 線の始まりの端, 線の終わりの端)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 端が NULL かどちらかの番号が 0 から 3 でなければ InvalidParameter でどちらも変えない。他は両方替えて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, EnumNumber, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn set_custom_line_cap_stroke_caps(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, start, end): (GpCap, EnumNumber, EnumNumber)) -> Result<Reply, End> {
    const API: &str = "GdipSetCustomLineCapStrokeCaps";
    match objects::held_mut::<Cap>(ctx, API, cap.0)? {
        Ok(cap) => {
            let (Some(start), Some(end)) = (LineCap::of(start.0), LineCap::of(end.0)) else { return Ok(Status::InvalidParameter.reply()) };
            cap.start = start;
            cap.end = end;
            Ok(Status::Ok.reply())
        }
        Err(status) => Ok(status.reply()),
    }
}

/// `GdipSetCustomLineCapBaseInset(端, 底の引っ込み)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 端が NULL なら InvalidParameter、他は底の引っ込みをビットのまま替えて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, Real)) -> Result<Reply, End>)]
pub(super) fn set_custom_line_cap_base_inset(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, inset): (GpCap, Real)) -> Result<Reply, End> {
    store(ctx, "GdipSetCustomLineCapBaseInset", cap.0, inset, |cap| &mut cap.inset)
}

/// `GdipSetCustomLineCapWidthScale(端, 幅の倍率)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 端が NULL なら InvalidParameter、他は幅の倍率をビットのまま替えて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, Real)) -> Result<Reply, End>)]
pub(super) fn set_custom_line_cap_width_scale(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, scale): (GpCap, Real)) -> Result<Reply, End> {
    store(ctx, "GdipSetCustomLineCapWidthScale", cap.0, scale, |cap| &mut cap.scale)
}

/// `GdipSetCustomLineCapStrokeJoin(端, 線のつなぎ)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 端が NULL なら InvalidParameter、他は線のつなぎの番号を確かめずに替えて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn set_custom_line_cap_stroke_join(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, join): (GpCap, EnumNumber)) -> Result<Reply, End> {
    store(ctx, "GdipSetCustomLineCapStrokeJoin", cap.0, join.0, |cap| &mut cap.join)
}
