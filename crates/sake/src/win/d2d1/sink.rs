//! 道 (ID2D1PathGeometry) と口 (ID2D1GeometrySink) の方法。状態の規則は [`super::path`]。
//!
//! 口の線の方法は、弧の半径と列挙の他は、点の値を確かめずに受ける (NaN と無限大の点も誤りにならない)。

use super::D2d1;
use super::factory::{E_INVALIDARG, answer, known_fill, reals, refuse};
use super::marks::Flags;
use crate::win::args;
use super::figure::{Outline, Piece, Point};
use super::object::{Body, Object, create, given, made, stranger};
use super::scene::WRONG_STATE;
use super::path::{Counts, Fault, Path, Step};
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::args::{ComObject, DataLength, EnumNumber};
use crate::win::ctx::Ctx;
use crate::win::ole32::com::S_OK;
use crate::win::real::Real;

/// 線の旗 (D2D1_PATH_SEGMENT) の全て。
const SEGMENT_FLAGS: u32 = 3;
/// 弧の最後の向き (D2D1_SWEEP_DIRECTION) と大きさ (D2D1_ARC_SIZE)。
const LAST_ARC: u32 = 1;
/// 図形の最後の始め方 (D2D1_FIGURE_BEGIN_HOLLOW)。
const LAST_BEGIN: u32 = 1;

/// 誤りの HRESULT。
///
/// # 契約
/// - 後: 順の誤りは D2DERR_WRONG_STATE、知らない値は E_INVALIDARG @test(sake::guests d2dfact::the_default_host_matches_windows)
const fn failure(fault: Fault) -> Reply {
    Reply::Return(match fault {
        Fault::State => WRONG_STATE,
        Fault::Argument => E_INVALIDARG,
    })
}

/// 方法 `api` を呼んだ口 `this` の道の状態と輪郭。
///
/// # 契約
/// - 拒む: 口のポインタでなければ `NotObject`
/// - 後: 口の持つ道の状態と輪郭 @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32) -> Result<(&mut Path, &mut Outline), End>)]
fn target<'c>(ctx: &'c mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32) -> Result<(&'c mut Path, &'c mut Outline), End> {
    let Some(Object::Sink(path)) = ctx.dll().objects.kind_ref(this) else { return Err(stranger(api)) };
    let path = *path;
    match ctx.dll_mut().objects.kind_mut(path) {
        Some(Object::Made(_, Body::Path(path, outline))) => Ok((path, outline)),
        _ => Err(stranger(api)),
    }
}

/// 口 `this` の、戻り値の無い方法の呼び出し `step`。道が受ければ、輪郭を `draw` で変える。
///
/// # 契約
/// - 拒む: 口のポインタでなければ `NotObject`
/// - 後: 道の状態は [`Path::take`] の後の状態で、受けた呼び出しだけが輪郭に入る @test(sake::guests d2dfact::the_default_host_matches_windows) @test(sake::guests d2dgeom::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn<F>(&mut Ctx<D2d1>, &str, (u32, Step), F) -> Result<Reply, End>)]
fn step<F: FnOnce(&mut Outline)>(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, (this, step): (u32, Step), draw: F) -> Result<Reply, End> {
    let (path, outline) = target(ctx, api, this)?;
    if path.take(step) {
        draw(outline);
    }
    Ok(Reply::Return(0))
}

/// 口 `this` に、番地 `at` の `count` 個の `N` 語の記述の線を足す。
///
/// # 契約
/// - 拒む: 口のポインタでなければ `NotObject`、受ける線の番地が NULL なら `NullPointer`
/// - 後: 道が受ければ、記述ごとに `draw` した輪郭。触れられなければ access violation の答え @test(sake::guests d2dgeom::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 線を数えた後で読む途中で止まる
///
/// 篩型で絞らない: 番地と個数はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, (u32, Va, u32), fn(&mut Outline, [Real; N])) -> Result<Reply, End>)]
fn stretch<const N: usize>(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, (this, at, count): (u32, Va, u32), draw: fn(&mut Outline, [Real; N])) -> Result<Reply, End> where [u32; N]: crate::win::env::abi::Layout {
    if !target(ctx, api, this)?.0.take(Step::Segments(count)) || count == 0 {
        return Ok(Reply::Return(0));
    }
    given(api, &[at])?;
    let size = super::factory::length(N)?.wrapping_mul(4);
    for index in 0..count {
        let place = at.get().wrapping_add(index.wrapping_mul(size));
        match ctx.read_or_raise::<[u32; N]>(Va::new(place))? {
            Ok(words) => draw(target(ctx, api, this)?.1, reals(words)),
            Err(raised) => return Ok(raised),
        }
    }
    Ok(Reply::Return(0))
}

/// 二つの数ずつの点。
const fn pair([a, b, c, d]: [Real; 4]) -> [Point; 2] {
    [[a, b], [c, d]]
}

/// ID2D1PathGeometry1::Open。
///
/// # 契約
/// - 拒む: 道のポインタでないか、NULL の出力先なら `End`
/// - 後: 初めてなら、道の参照を一つ持つ口を書いて S_OK。二度目からは (口を放しても閉じても) D2DERR_WRONG_STATE で、NULL を書く @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn open(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1PathGeometry1::Open";
    given(API, &[out])?;
    let Some(Object::Made(_, Body::Path(path, _))) = ctx.dll_mut().objects.kind_mut(this.0) else { return Err(stranger(API)) };
    if path.open().is_err() {
        return refuse(ctx, API, out, WRONG_STATE);
    }
    let sink = create(ctx, API, Object::Sink(this.0))?;
    Ok(ctx.write_or_raise(out, &sink.to_le_bytes())?.err().unwrap_or(Reply::Return(S_OK)))
}

/// 道 `this` の数から選んだ一つを出力先 `out` に書く。
///
/// # 契約
/// - 拒む: 道のポインタでなければ `NotObject`、NULL の出力先は `NullPointer`
/// - 後: 数があれば書いて S_OK、無ければ [`Path::counts`] の誤り @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, (u32, Va), fn(Counts) -> u32) -> Result<Reply, End>)]
fn counted(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, (this, out): (u32, Va), pick: fn(Counts) -> u32) -> Result<Reply, End> {
    let (_, Body::Path(path, _)) = made(ctx.dll(), api, this)? else { return Err(stranger(api)) };
    match path.counts() {
        Ok(counts) => answer(ctx, api, out, &[pick(counts)]),
        Err(fault) => Ok(failure(fault)),
    }
}

/// ID2D1PathGeometry1::GetSegmentCount。
///
/// # 契約
/// - 拒む: 道のポインタでないか、NULL の出力先なら `End`
/// - 後: 口を誤り無く閉じた道なら数を書いて S_OK。他は D2DERR_WRONG_STATE で、出力先を変えない @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_segment_count(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    counted(ctx, "ID2D1PathGeometry1::GetSegmentCount", (this.0, out), |counts| counts.segments)
}

/// ID2D1PathGeometry1::GetFigureCount。
///
/// # 契約
/// - 拒む: 道のポインタでないか、NULL の出力先なら `End`
/// - 後: 口を誤り無く閉じた道なら数を書いて S_OK。他は D2DERR_WRONG_STATE で、出力先を変えない @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_figure_count(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    counted(ctx, "ID2D1PathGeometry1::GetFigureCount", (this.0, out), |counts| counts.figures)
}

/// ID2D1GeometrySink::SetFillMode。
///
/// # 契約
/// - 拒む: 口のポインタでなければ `End`
/// - 後: 知らない塗り方なら口が誤りを覚える @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn set_fill_mode(ctx: &mut Ctx<'_, '_, D2d1>, (this, mode): (ComObject, EnumNumber)) -> Result<Reply, End> {
    step(ctx, "ID2D1GeometrySink::SetFillMode", (this.0, Step::Setting(known_fill(mode.0))), |outline| outline.winding = mode.0 != 0)
}

/// ID2D1GeometrySink::SetSegmentFlags。
///
/// # 契約
/// - 拒む: 口のポインタでなければ `End`
/// - 後: 知らない旗があれば口が誤りを覚える @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, args::Flags)) -> Result<Reply, End>)]
pub(super) fn set_segment_flags(ctx: &mut Ctx<'_, '_, D2d1>, (this, flags): (ComObject, args::Flags)) -> Result<Reply, End> {
    step(ctx, "ID2D1GeometrySink::SetSegmentFlags", (this.0, Step::Setting(flags.0 & !SEGMENT_FLAGS == 0)), |outline| outline.mark = Flags::of(flags.0))
}

/// ID2D1GeometrySink::BeginFigure。
///
/// # 契約
/// - 拒む: 口のポインタでなければ `End`
/// - 後: 図形を始める @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Real, Real, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn begin_figure(ctx: &mut Ctx<'_, '_, D2d1>, (this, x, y, begin): (ComObject, Real, Real, EnumNumber)) -> Result<Reply, End> {
    step(ctx, "ID2D1GeometrySink::BeginFigure", (this.0, Step::Begin(begin.0 <= LAST_BEGIN)), |outline| outline.begin([x, y], begin.0 == 0))
}

/// ID2D1GeometrySink::AddLines。
///
/// # 契約
/// - 拒む: 口のポインタでなければ `End`
/// - 後: `count` 本の線を足す @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 点の並びを読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn add_lines(ctx: &mut Ctx<'_, '_, D2d1>, (this, points, count): (ComObject, Va, DataLength)) -> Result<Reply, End> {
    stretch::<2>(ctx, "ID2D1GeometrySink::AddLines", (this.0, points, count.0), |outline, point| outline.add(Piece::Line(point)))
}

/// ID2D1GeometrySink::AddBeziers。
///
/// # 契約
/// - 拒む: 口のポインタでなければ `End`
/// - 後: `count` 本の曲線を足す @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 点の並びを読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn add_beziers(ctx: &mut Ctx<'_, '_, D2d1>, (this, curves, count): (ComObject, Va, DataLength)) -> Result<Reply, End> {
    stretch::<6>(ctx, "ID2D1GeometrySink::AddBeziers", (this.0, curves, count.0), Outline::bend)
}

/// ID2D1GeometrySink::EndFigure。
///
/// # 契約
/// - 拒む: 口のポインタでなければ `End`
/// - 後: 図形を終える。閉じれば線が一つ増える @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn end_figure(ctx: &mut Ctx<'_, '_, D2d1>, (this, end): (ComObject, EnumNumber)) -> Result<Reply, End> {
    step(ctx, "ID2D1GeometrySink::EndFigure", (this.0, Step::End(match end.0 { 0 => Some(false), 1 => Some(true), _ => None })), |outline| outline.end(end.0 == 1))
}

/// ID2D1GeometrySink::AddLine。
///
/// # 契約
/// - 拒む: 口のポインタでなければ `End`
/// - 後: 線を一本足す @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Real, Real)) -> Result<Reply, End>)]
pub(super) fn add_line(ctx: &mut Ctx<'_, '_, D2d1>, (this, x, y): (ComObject, Real, Real)) -> Result<Reply, End> {
    step(ctx, "ID2D1GeometrySink::AddLine", (this.0, Step::Segments(1)), |outline| outline.add(Piece::Line([x, y])))
}

/// ID2D1GeometrySink::AddBezier。
///
/// # 契約
/// - 拒む: 口のポインタでなければ `End`
/// - 後: 曲線を一本足す @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 点の並びを読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn add_bezier(ctx: &mut Ctx<'_, '_, D2d1>, (this, curve): (ComObject, Va)) -> Result<Reply, End> {
    stretch::<6>(ctx, "ID2D1GeometrySink::AddBezier", (this.0, curve, 1), Outline::bend)
}

/// ID2D1GeometrySink::AddQuadraticBezier。
///
/// # 契約
/// - 拒む: 口のポインタでなければ `End`
/// - 後: 二次の曲線を一本足す @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 点の並びを読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn add_quadratic_bezier(ctx: &mut Ctx<'_, '_, D2d1>, (this, curve): (ComObject, Va)) -> Result<Reply, End> {
    stretch::<4>(ctx, "ID2D1GeometrySink::AddQuadraticBezier", (this.0, curve, 1), |outline, points| outline.pull(pair(points)))
}

/// ID2D1GeometrySink::AddQuadraticBeziers。
///
/// # 契約
/// - 拒む: 口のポインタでなければ `End`
/// - 後: `count` 本の二次の曲線を足す @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 点の並びを読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn add_quadratic_beziers(ctx: &mut Ctx<'_, '_, D2d1>, (this, curves, count): (ComObject, Va, DataLength)) -> Result<Reply, End> {
    stretch::<4>(ctx, "ID2D1GeometrySink::AddQuadraticBeziers", (this.0, curves, count.0), |outline, points| outline.pull(pair(points)))
}

/// 弧の記述 (D2D1_ARC_SEGMENT の 7 語) を道が受けるか。
///
/// # 契約
/// - 後: 二つの半径が負でなく (-0 と NaN は負でない)、向きと大きさが 0 か 1 なら `true`。点と傾きは見ない @kani(d2d_arcs) @test(sake::guests d2dfact::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
pub(super) fn drawable([_, _, width, height, _, sweep, size]: [u32; 7]) -> bool {
    let negative = |radius: u32| Real::from_bits(radius).below(Real::ZERO);
    !negative(width) && !negative(height) && sweep <= LAST_ARC && size <= LAST_ARC
}

/// ID2D1GeometrySink::AddArc。
///
/// # 契約
/// - 拒む: 口のポインタでないか、NULL の記述なら `End`
/// - 後: 弧を一本足す。[`drawable`] でなければ口が誤りを覚える @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn add_arc(ctx: &mut Ctx<'_, '_, D2d1>, (this, arc): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1GeometrySink::AddArc";
    given(API, &[arc])?;
    match ctx.read_or_raise::<[u32; 7]>(arc)? {
        Ok(words) => step(ctx, API, (this.0, Step::Arc(drawable(words))), |outline| outline.turn(words)),
        Err(raised) => Ok(raised),
    }
}

/// ID2D1GeometrySink::Close。
///
/// # 契約
/// - 拒む: 口のポインタでなければ `End`
/// - 後: [`Path::close`] の答え @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn close(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(match target(ctx, "ID2D1GeometrySink::Close", this.0)?.0.close() {
        Ok(()) => Reply::Return(S_OK),
        Err(fault) => failure(fault),
    })
}
