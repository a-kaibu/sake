//! GDI+ の線の端 (GpCustomLineCap と GpAdjustableArrowCap) の 23 個の関数。
//!
//! 道から作れるかと矢じりの形の規則は [`rules`] にある。どの関数も最後のエラーを変えない (guest/gdipcap.golden)。

mod rules;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::args::{Bool32, EnumNumber, GpCap, GpPath};
use crate::win::cases::GdiplusCase;
use crate::win::ctx::Ctx;
use crate::win::gdiplus::Gdiplus;
use crate::win::gdiplus::objects;
use crate::win::gdiplus::path::Path;
use crate::win::real::Real;
use crate::win::gdiplus::status::Status;

pub(in crate::win) use self::rules::Cap;
use self::rules::{Arrow, LineCap, Part};

/// 線の端の関数。
pub static APIS: [Api; 23] = [
    api!(Gdiplus, "GdipCloneCustomLineCap", typed clone_custom_line_cap),
    api!(Gdiplus, "GdipCreateAdjustableArrowCap", typed create_adjustable_arrow_cap),
    api!(Gdiplus, "GdipCreateCustomLineCap", typed create_custom_line_cap),
    api!(Gdiplus, "GdipDeleteCustomLineCap", typed delete_custom_line_cap),
    api!(Gdiplus, "GdipGetAdjustableArrowCapFillState", typed get_adjustable_arrow_cap_fill_state),
    api!(Gdiplus, "GdipGetAdjustableArrowCapHeight", typed get_adjustable_arrow_cap_height),
    api!(Gdiplus, "GdipGetAdjustableArrowCapMiddleInset", typed get_adjustable_arrow_cap_middle_inset),
    api!(Gdiplus, "GdipGetAdjustableArrowCapWidth", typed get_adjustable_arrow_cap_width),
    api!(Gdiplus, "GdipGetCustomLineCapBaseCap", typed get_custom_line_cap_base_cap),
    api!(Gdiplus, "GdipGetCustomLineCapBaseInset", typed get_custom_line_cap_base_inset),
    api!(Gdiplus, "GdipGetCustomLineCapStrokeCaps", typed get_custom_line_cap_stroke_caps),
    api!(Gdiplus, "GdipGetCustomLineCapStrokeJoin", typed get_custom_line_cap_stroke_join),
    api!(Gdiplus, "GdipGetCustomLineCapType", typed get_custom_line_cap_type),
    api!(Gdiplus, "GdipGetCustomLineCapWidthScale", typed get_custom_line_cap_width_scale),
    api!(Gdiplus, "GdipSetAdjustableArrowCapFillState", typed set_adjustable_arrow_cap_fill_state),
    api!(Gdiplus, "GdipSetAdjustableArrowCapHeight", typed set_adjustable_arrow_cap_height),
    api!(Gdiplus, "GdipSetAdjustableArrowCapMiddleInset", typed set_adjustable_arrow_cap_middle_inset),
    api!(Gdiplus, "GdipSetAdjustableArrowCapWidth", typed set_adjustable_arrow_cap_width),
    api!(Gdiplus, "GdipSetCustomLineCapBaseCap", typed set_custom_line_cap_base_cap),
    api!(Gdiplus, "GdipSetCustomLineCapBaseInset", typed set_custom_line_cap_base_inset),
    api!(Gdiplus, "GdipSetCustomLineCapStrokeCaps", typed set_custom_line_cap_stroke_caps),
    api!(Gdiplus, "GdipSetCustomLineCapStrokeJoin", typed set_custom_line_cap_stroke_join),
    api!(Gdiplus, "GdipSetCustomLineCapWidthScale", typed set_custom_line_cap_width_scale),
];

/// ポインタ `handle` の道。NULL は点の無い道とする。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: NULL なら点の無い道 (点の無い道を渡すのと同じ答えになる)、他はその道 @test(sake::guests gdipcap::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
fn path_or_none(ctx: &Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32) -> Result<Path, End> {
    Ok(objects::held_object::<Path>(ctx, api, handle)?.unwrap_or_default())
}

/// ポインタ `handle` の矢じりの一つの値を `part` にする。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、矢じりでなければ `NotAnArrow`
/// - 後: NULL なら InvalidParameter、今の値と等しければ何も変えずに Ok、他は [`Cap::reshape`] で作り直して Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ポインタと値はゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, u32, Part) -> Result<Reply, End>)]
fn reshape(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32, part: Part) -> Result<Reply, End> {
    match objects::held_mut::<Cap>(ctx, api, handle)? {
        Ok(cap) => {
            let Some(arrow) = cap.shape.arrow() else { return Err(unsupported(api, GdiplusCase::NotAnArrow)) };
            if let Some(arrow) = arrow.with(part) {
                cap.reshape(arrow);
            }
            Ok(Status::Ok.reply())
        }
        Err(status) => Ok(status.reply()),
    }
}

/// ポインタ `handle` の端の、`place` の指す値を `value` にする。
///
/// # 契約
/// - 拒む: [`objects::held_mut`] の拒むもの
/// - 後: 端が NULL なら InvalidParameter、他は値を確かめずに替えて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ポインタと値はゲストの値でどの値でも
#[flux_rs::spec(fn<T>(&mut Ctx<Gdiplus>, &str, u32, T, fn(&mut Cap) -> &mut T) -> Result<Reply, End>)]
fn store<T>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32, value: T, place: fn(&mut Cap) -> &mut T) -> Result<Reply, End> {
    match objects::held_mut::<Cap>(ctx, api, handle)? {
        Ok(cap) => {
            *place(cap) = value;
            Ok(Status::Ok.reply())
        }
        Err(status) => Ok(status.reply()),
    }
}

/// `GdipCreateCustomLineCap(塗りの道, 線の道, 底の端, 底の引っ込み, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、番号が尽きれば `End`
/// - 後: 起きていなければ GdiplusNotInitialized、出力先か両方の道が NULL なら InvalidParameter で出力先に触れない。他は [`rules::fits`] が拒めば NULL を書いてその状態、拒まなければ新しい線の端のポインタを書いて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpPath, GpPath, EnumNumber, Real, Va)) -> Result<Reply, End>)]
fn create_custom_line_cap(ctx: &mut Ctx<'_, '_, Gdiplus>, (fill, stroke, base, inset, out): (GpPath, GpPath, EnumNumber, Real, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCreateCustomLineCap";
    if let Some(status) = objects::refused_output(ctx, out) {
        return Ok(status.reply());
    }
    if fill.0 == 0 && stroke.0 == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let (fill, stroke) = (path_or_none(ctx, API, fill.0)?, path_or_none(ctx, API, stroke.0)?);
    match rules::fits(&fill, &stroke) {
        Ok(()) => objects::give_object(ctx, API, Cap::plain(base.0, inset), out),
        Err(status) => objects::give_nothing(ctx, status, out),
    }
}

/// `GdipCreateAdjustableArrowCap(高さ, 幅, 塗るか, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::give_object`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter、他は中の切れ込みが 0 の矢じり ([`Cap::arrow`]) のポインタを書いて Ok。塗りの長さは確かめない @test(sake::guests gdipcap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Real, Real, Bool32, Va)) -> Result<Reply, End>)]
fn create_adjustable_arrow_cap(ctx: &mut Ctx<'_, '_, Gdiplus>, (height, width, filled, out): (Real, Real, Bool32, Va)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, Va)) -> Result<Reply, End>)]
fn clone_custom_line_cap(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, out): (GpCap, Va)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap,)) -> Result<Reply, End>)]
fn delete_custom_line_cap(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap,): (GpCap,)) -> Result<Reply, End> {
    objects::discard_object::<Cap>(ctx, "GdipDeleteCustomLineCap", cap.0)
}

/// `GdipGetCustomLineCapType(端, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 端か出力先が NULL なら InvalidParameter、他は種類の番号 (道から作った端は 0、矢じりは 1)を書いて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, Va)) -> Result<Reply, End>)]
fn get_custom_line_cap_type(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, out): (GpCap, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetCustomLineCapType", cap.0, out, |cap: &Cap| Ok(cap.shape.kind()))
}

/// `GdipGetCustomLineCapBaseCap(端, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 端か出力先が NULL なら InvalidParameter、他は底の端の番号を書いて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, Va)) -> Result<Reply, End>)]
fn get_custom_line_cap_base_cap(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, out): (GpCap, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetCustomLineCapBaseCap", cap.0, out, |cap: &Cap| Ok(cap.base.number()))
}

/// `GdipGetCustomLineCapBaseInset(端, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 端か出力先が NULL なら InvalidParameter、他は底の引っ込みを書いて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, Va)) -> Result<Reply, End>)]
fn get_custom_line_cap_base_inset(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, out): (GpCap, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetCustomLineCapBaseInset", cap.0, out, |cap: &Cap| Ok(cap.inset.bits()))
}

/// `GdipGetCustomLineCapWidthScale(端, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 端か出力先が NULL なら InvalidParameter、他は幅の倍率を書いて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, Va)) -> Result<Reply, End>)]
fn get_custom_line_cap_width_scale(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, out): (GpCap, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetCustomLineCapWidthScale", cap.0, out, |cap: &Cap| Ok(cap.scale.bits()))
}

/// `GdipGetCustomLineCapStrokeJoin(端, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 端か出力先が NULL なら InvalidParameter、他は線のつなぎの番号を書いて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, Va)) -> Result<Reply, End>)]
fn get_custom_line_cap_stroke_join(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, out): (GpCap, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetCustomLineCapStrokeJoin", cap.0, out, |cap: &Cap| Ok(cap.join))
}

/// `GdipGetCustomLineCapStrokeCaps(端, 始まりの出力先, 終わりの出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: どれかが NULL なら InvalidParameter でどちらの出力先にも触れない。他は線の始まりと終わりの端の番号を書いて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, Va, Va)) -> Result<Reply, End>)]
fn get_custom_line_cap_stroke_caps(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, start, end): (GpCap, Va, Va)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, EnumNumber)) -> Result<Reply, End>)]
fn set_custom_line_cap_base_cap(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, base): (GpCap, EnumNumber)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, EnumNumber, EnumNumber)) -> Result<Reply, End>)]
fn set_custom_line_cap_stroke_caps(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, start, end): (GpCap, EnumNumber, EnumNumber)) -> Result<Reply, End> {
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
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, Real)) -> Result<Reply, End>)]
fn set_custom_line_cap_base_inset(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, inset): (GpCap, Real)) -> Result<Reply, End> {
    store(ctx, "GdipSetCustomLineCapBaseInset", cap.0, inset, |cap| &mut cap.inset)
}

/// `GdipSetCustomLineCapWidthScale(端, 幅の倍率)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 端が NULL なら InvalidParameter、他は幅の倍率をビットのまま替えて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, Real)) -> Result<Reply, End>)]
fn set_custom_line_cap_width_scale(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, scale): (GpCap, Real)) -> Result<Reply, End> {
    store(ctx, "GdipSetCustomLineCapWidthScale", cap.0, scale, |cap| &mut cap.scale)
}

/// `GdipSetCustomLineCapStrokeJoin(端, 線のつなぎ)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの
/// - 後: 端が NULL なら InvalidParameter、他は線のつなぎの番号を確かめずに替えて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, EnumNumber)) -> Result<Reply, End>)]
fn set_custom_line_cap_stroke_join(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, join): (GpCap, EnumNumber)) -> Result<Reply, End> {
    store(ctx, "GdipSetCustomLineCapStrokeJoin", cap.0, join.0, |cap| &mut cap.join)
}

/// `GdipGetAdjustableArrowCapHeight(端, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、矢じりでなければ `NotAnArrow`
/// - 後: 端か出力先が NULL なら InvalidParameter、他は高さを書いて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, Va)) -> Result<Reply, End>)]
fn get_adjustable_arrow_cap_height(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, out): (GpCap, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetAdjustableArrowCapHeight";
    objects::tell(ctx, API, cap.0, out, |cap: &Cap| cap.shape.arrow().map(|arrow| arrow.height.bits()).ok_or_else(|| unsupported(API, GdiplusCase::NotAnArrow)))
}

/// `GdipSetAdjustableArrowCapHeight(端, 高さ)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、矢じりでなければ `NotAnArrow`
/// - 後: 端が NULL なら InvalidParameter、今の高さと等しければ何も変えず (底の端と底の引っ込みも)、他は高さを替えて底の端と底の引っ込みを矢じりのものに戻し、どちらも Ok ([`Arrow::with`]) @test(sake::guests gdipcap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, Real)) -> Result<Reply, End>)]
fn set_adjustable_arrow_cap_height(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, height): (GpCap, Real)) -> Result<Reply, End> {
    reshape(ctx, "GdipSetAdjustableArrowCapHeight", cap.0, Part::Height(height))
}

/// `GdipGetAdjustableArrowCapWidth(端, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、矢じりでなければ `NotAnArrow`
/// - 後: 端か出力先が NULL なら InvalidParameter、他は幅を書いて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, Va)) -> Result<Reply, End>)]
fn get_adjustable_arrow_cap_width(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, out): (GpCap, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetAdjustableArrowCapWidth";
    objects::tell(ctx, API, cap.0, out, |cap: &Cap| cap.shape.arrow().map(|arrow| arrow.width.bits()).ok_or_else(|| unsupported(API, GdiplusCase::NotAnArrow)))
}

/// `GdipSetAdjustableArrowCapWidth(端, 幅)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、矢じりでなければ `NotAnArrow`
/// - 後: 端が NULL なら InvalidParameter、今の幅と等しければ何も変えず (底の端と底の引っ込みも)、他は幅を替えて底の端と底の引っ込みを矢じりのものに戻し、どちらも Ok ([`Arrow::with`]) @test(sake::guests gdipcap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, Real)) -> Result<Reply, End>)]
fn set_adjustable_arrow_cap_width(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, width): (GpCap, Real)) -> Result<Reply, End> {
    reshape(ctx, "GdipSetAdjustableArrowCapWidth", cap.0, Part::Width(width))
}

/// `GdipGetAdjustableArrowCapMiddleInset(端, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、矢じりでなければ `NotAnArrow`
/// - 後: 端か出力先が NULL なら InvalidParameter、他は中の切れ込みを書いて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, Va)) -> Result<Reply, End>)]
fn get_adjustable_arrow_cap_middle_inset(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, out): (GpCap, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetAdjustableArrowCapMiddleInset";
    objects::tell(ctx, API, cap.0, out, |cap: &Cap| cap.shape.arrow().map(|arrow| arrow.middle.bits()).ok_or_else(|| unsupported(API, GdiplusCase::NotAnArrow)))
}

/// `GdipSetAdjustableArrowCapMiddleInset(端, 中の切れ込み)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、矢じりでなければ `NotAnArrow`
/// - 後: 端が NULL なら InvalidParameter、今の中の切れ込みと等しければ何も変えず (底の端と底の引っ込みも)、他は中の切れ込みを替えて底の端と底の引っ込みを矢じりのものに戻し、どちらも Ok ([`Arrow::with`]) @test(sake::guests gdipcap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, Real)) -> Result<Reply, End>)]
fn set_adjustable_arrow_cap_middle_inset(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, middle): (GpCap, Real)) -> Result<Reply, End> {
    reshape(ctx, "GdipSetAdjustableArrowCapMiddleInset", cap.0, Part::Middle(middle))
}

/// `GdipGetAdjustableArrowCapFillState(端, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、矢じりでなければ `NotAnArrow`
/// - 後: 端か出力先が NULL なら InvalidParameter、他は塗るかの値 (渡した 32 ビットのまま)を書いて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, Va)) -> Result<Reply, End>)]
fn get_adjustable_arrow_cap_fill_state(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, out): (GpCap, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetAdjustableArrowCapFillState";
    objects::tell(ctx, API, cap.0, out, |cap: &Cap| cap.shape.arrow().map(|arrow| arrow.filled).ok_or_else(|| unsupported(API, GdiplusCase::NotAnArrow)))
}

/// `GdipSetAdjustableArrowCapFillState(端, 塗るか)`。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、矢じりでなければ `NotAnArrow`
/// - 後: 端が NULL なら InvalidParameter、今の塗るかと等しければ何も変えず (底の端と底の引っ込みも)、他は塗るかを替えて底の端と底の引っ込みを矢じりのものに戻し、どちらも Ok ([`Arrow::with`]) @test(sake::guests gdipcap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpCap, Bool32)) -> Result<Reply, End>)]
fn set_adjustable_arrow_cap_fill_state(ctx: &mut Ctx<'_, '_, Gdiplus>, (cap, filled): (GpCap, Bool32)) -> Result<Reply, End> {
    reshape(ctx, "GdipSetAdjustableArrowCapFillState", cap.0, Part::Filled(filled.0))
}
