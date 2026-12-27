//! 図形の値を読む方法。どれも作ったときの値をそのまま返す (guest/d2dfact.golden の *.get・group.*・transformed.* の行)。

use sake_d2d1_core::places::Table;
use super::D2d1;
use super::factory::{answer, length, raw};
use super::object::{Body, given, hand_over, made, stranger};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::{ComObject, DataLength};
use sake::win::ctx::Ctx;

/// ID2D1RectangleGeometry::GetRect。
///
/// # 契約
/// - 拒む: その物のポインタでないか、NULL の出力先なら `End`
/// - 後: 左、上、右、下を書く @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_rect(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RectangleGeometry::GetRect";
    let (_, Body::Rectangle(rect)) = made(ctx.dll(), API, this.0)? else { return Err(stranger(API)) };
    let values = raw(*rect);
    answer(ctx, API, out, &values)
}

/// ID2D1RoundedRectangleGeometry::GetRoundedRect。
///
/// # 契約
/// - 拒む: その物のポインタでないか、NULL の出力先なら `End`
/// - 後: 長方形と、横と縦の半径を書く @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_rounded_rect(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RoundedRectangleGeometry::GetRoundedRect";
    let (_, Body::Rounded(rect)) = made(ctx.dll(), API, this.0)? else { return Err(stranger(API)) };
    let values = raw(*rect);
    answer(ctx, API, out, &values)
}

/// ID2D1EllipseGeometry::GetEllipse。
///
/// # 契約
/// - 拒む: その物のポインタでないか、NULL の出力先なら `End`
/// - 後: 中心と、横と縦の半径を書く @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_ellipse(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1EllipseGeometry::GetEllipse";
    let (_, Body::Ellipse(ellipse)) = made(ctx.dll(), API, this.0)? else { return Err(stranger(API)) };
    let values = raw(*ellipse);
    answer(ctx, API, out, &values)
}

/// ID2D1TransformedGeometry::GetTransform。
///
/// # 契約
/// - 拒む: その物のポインタでないか、NULL の出力先なら `End`
/// - 後: 行列を書く @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_transform(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1TransformedGeometry::GetTransform";
    let (_, Body::Transformed(_, matrix)) = made(ctx.dll(), API, this.0)? else { return Err(stranger(API)) };
    let values = raw(*matrix);
    answer(ctx, API, out, &values)
}

/// ID2D1TransformedGeometry::GetSourceGeometry。
///
/// # 契約
/// - 拒む: 変換した図形のポインタでないか、NULL の出力先なら `End`
/// - 後: 元の図形の参照を一つ増やしてポインタを書く @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_source_geometry(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1TransformedGeometry::GetSourceGeometry";
    given(API, &[out])?;
    let (_, Body::Transformed(source, _)) = made(ctx.dll(), API, this.0)? else { return Err(stranger(API)) };
    let source = *source;
    hand_over(ctx, API, source, out, Reply::Return(0))
}

/// ID2D1GeometryGroup::GetFillMode。
///
/// # 契約
/// - 拒む: その物のポインタでなければ `End`
/// - 後: 塗り方 @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_fill_mode(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1GeometryGroup::GetFillMode";
    match made(ctx.dll(), API, this.0)? {
        (_, Body::Group(group)) => Ok(Reply::Return(group.mode)),
        _ => Err(stranger(API)),
    }
}

/// ID2D1GeometryGroup::GetSourceGeometryCount。
///
/// # 契約
/// - 拒む: その物のポインタでなければ `End`
/// - 後: 元の図形の並びの長さ @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_source_geometry_count(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1GeometryGroup::GetSourceGeometryCount";
    match made(ctx.dll(), API, this.0)? {
        (_, Body::Group(group)) => Ok(Reply::Return(length(group.sources.len())?)),
        _ => Err(stranger(API)),
    }
}

/// ID2D1GeometryGroup::GetSourceGeometries。
///
/// # 契約
/// - 拒む: 図形の集まりのポインタでないか、`count` が 0 でないのに NULL の出力先なら `End`
/// - 後: `count` 個の欄に、並びの順に元の図形の参照を一つずつ増やしてポインタを書き、並びの後の欄には NULL を書く @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn get_source_geometries(ctx: &mut Ctx<'_, '_, D2d1>, (this, out, count): (ComObject, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "ID2D1GeometryGroup::GetSourceGeometries";
    let (_, Body::Group(group)) = made(ctx.dll(), API, this.0)? else { return Err(stranger(API)) };
    let group = group.clone();
    if count.0 != 0 {
        given(API, &[out])?;
    }
    for at in 0..count.0 {
        let place = Va::new(Table { base: out.get(), stride: 4 }.at(at));
        let reply = match group.source(at) {
            Some(source) => hand_over(ctx, API, source, place, Reply::Return(0))?,
            None => answer(ctx, API, place, &[0])?,
        };
        if let Reply::Raise(_) = reply {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(0))
}
