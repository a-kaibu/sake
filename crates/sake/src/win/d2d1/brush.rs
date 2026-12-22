//! ブラシ (単色と線形グラデーション) と色の並び (ID2D1GradientStopCollection) の状態と方法。
//!
//! 値はどれも確かめずにそのまま持つ (guest/d2dbrush.golden)。

use super::D2d1;
use super::factory::{E_INVALIDARG, answer, length, raw, reals, refuse};
use super::object::{Object, Thing, given, hand_over, stranger, thing};
use super::state::structure;
use super::target::{keep, target};
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::ctx::Ctx;
use crate::win::real::Real;

/// 色の並びの一つの色 (D2D1_GRADIENT_STOP) の語の数。
const STOP_WORDS: usize = 5;
/// 色の並びの一つの色のバイト数。
const STOP_BYTES: u32 = 20;
/// 最後の混ぜ方 (D2D1_GAMMA_1_0)。
const LAST_GAMMA: u32 = 1;
/// 最後の外の塗り方 (D2D1_EXTEND_MODE_MIRROR)。
const LAST_EXTEND: u32 = 2;

/// どのブラシにもある値 (D2D1_BRUSH_PROPERTIES)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Look {
    /// 濃さ。
    pub(super) opacity: Real,
    /// 変換。
    pub(super) matrix: [Real; 6],
}

/// 単色のブラシ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Solid {
    /// 濃さと変換。
    pub(super) look: Look,
    /// 赤、緑、青、透け。
    pub(super) color: [Real; 4],
}

/// 線形グラデーションのブラシ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Linear {
    /// 濃さと変換。
    pub(super) look: Look,
    /// 始めの点。
    pub(super) start: [Real; 2],
    /// 終わりの点。
    pub(super) end: [Real; 2],
    /// 色の並びのポインタ。
    pub(super) stops: u32,
}

/// 色の並び。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Stops {
    /// 位置と、赤、緑、青、透け。
    pub(super) stops: Vec<[u32; STOP_WORDS]>,
    /// 混ぜ方 (D2D1_GAMMA)。
    pub(super) gamma: u32,
    /// 範囲の外の塗り方 (D2D1_EXTEND_MODE)。
    pub(super) extend: u32,
}

impl Look {
    /// 記述を渡さないブラシの値。
    const PLAIN: Look = Look { opacity: Real::ONE, matrix: [Real::ONE, Real::ZERO, Real::ZERO, Real::ONE, Real::ZERO, Real::ZERO] };
}

impl Stops {
    /// `count` 色の並びを、混ぜ方 `gamma` と外の塗り方 `extend` で作れるか。
    ///
    /// # 契約
    /// - 後: 色が一つより少なくなく、混ぜ方が 0 か 1、外の塗り方が 0 から 2 なら `true` @kani(d2d_stop_collections) @test(sake::guests d2dbrush::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(u32, u32, u32) -> bool)]
    pub(super) const fn acceptable(count: u32, gamma: u32, extend: u32) -> bool {
        count != 0 && gamma <= LAST_GAMMA && extend <= LAST_EXTEND
    }
}

/// 番地 `from` のブラシの記述 (D2D1_BRUSH_PROPERTIES)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 記述の値。NULL なら濃さ 1 と単位行列、触れられなければ access violation の答え @test(sake::guests d2dbrush::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Va) -> Result<Result<Look, Reply>, End>)]
fn look(ctx: &mut Ctx<'_, '_, D2d1>, from: Va) -> Result<Result<Look, Reply>, End> {
    if from.get() == 0 {
        return Ok(Ok(Look::PLAIN));
    }
    Ok(ctx.read_or_raise::<[u32; 7]>(from)?.map(|words| {
        let [opacity, xx, xy, yx, yy, x, y] = reals(words);
        let matrix = [xx, xy, yx, yy, x, y];
        Look { opacity, matrix }
    }))
}

/// 方法 `api` を呼んだブラシ `this` の、濃さと変換。
///
/// # 契約
/// - 拒む: ブラシのポインタでなければ `NotObject`
/// - 後: ブラシの濃さと変換
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&D2d1, &str, u32) -> Result<Look, End>)]
fn look_of(dll: &D2d1, api: &'static str, this: u32) -> Result<Look, End> {
    match thing(dll, api, this)?.1 {
        Thing::Solid(solid) => Ok(solid.look),
        Thing::Linear(linear) => Ok(linear.look),
        Thing::Target(_) | Thing::Bitmap(_) | Thing::Stops(_) => Err(stranger(api)),
    }
}

/// 方法 `api` を呼んだブラシ `this` の濃さと変換を `change` で変える。
///
/// # 契約
/// - 拒む: ブラシのポインタでなければ `NotObject`
/// - 後: `change` の変えた値を持つ
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn<F>(&mut Ctx<D2d1>, &str, u32, F) -> Result<Reply, End>)]
fn set_look<F: FnOnce(&mut Look)>(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32, change: F) -> Result<Reply, End> {
    match ctx.dll_mut().objects.kind_mut(this) {
        Some(Object::Owned(_, Thing::Solid(Solid { look, .. }) | Thing::Linear(Linear { look, .. }))) => {
            change(look);
            Ok(Reply::Return(0))
        }
        _ => Err(stranger(api)),
    }
}

/// 方法 `api` を呼んだ単色のブラシ `this`。
///
/// # 契約
/// - 拒む: 単色のブラシのポインタでなければ `NotObject`
/// - 後: ブラシ
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32) -> Result<&mut Solid, End>)]
fn solid<'c>(ctx: &'c mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32) -> Result<&'c mut Solid, End> {
    match ctx.dll_mut().objects.kind_mut(this) {
        Some(Object::Owned(_, Thing::Solid(solid))) => Ok(solid),
        _ => Err(stranger(api)),
    }
}

/// 方法 `api` を呼んだ線形グラデーションのブラシ `this`。
///
/// # 契約
/// - 拒む: 線形グラデーションのブラシのポインタでなければ `NotObject`
/// - 後: ブラシ
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32) -> Result<&mut Linear, End>)]
fn linear<'c>(ctx: &'c mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32) -> Result<&'c mut Linear, End> {
    match ctx.dll_mut().objects.kind_mut(this) {
        Some(Object::Owned(_, Thing::Linear(linear))) => Ok(linear),
        _ => Err(stranger(api)),
    }
}

/// 方法 `api` を呼んだ色の並び `this`。
///
/// # 契約
/// - 拒む: 色の並びのポインタでなければ `NotObject`
/// - 後: 色の並び
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&D2d1, &str, u32) -> Result<&Stops, End>)]
pub(super) fn stops<'c>(dll: &'c D2d1, api: &'static str, this: u32) -> Result<&'c Stops, End> {
    match thing(dll, api, this)?.1 {
        Thing::Stops(stops) => Ok(stops),
        Thing::Target(_) | Thing::Bitmap(_) | Thing::Solid(_) | Thing::Linear(_) => Err(stranger(api)),
    }
}

/// ID2D1RenderTarget::CreateSolidColorBrush。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の色か出力先なら `End`
/// - 後: 色と記述の値をそのまま持つブラシを作って S_OK @test(sake::guests d2dbrush::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (u32, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_solid_color_brush(ctx: &mut Ctx<'_, '_, D2d1>, (this, color, properties, out): (u32, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::CreateSolidColorBrush";
    target(ctx.dll(), API, this)?;
    given(API, &[color, out])?;
    let color = match ctx.read_or_raise::<[u32; 4]>(color)? {
        Ok(color) => reals(color),
        Err(raised) => return Ok(raised),
    };
    match look(ctx, properties)? {
        Ok(look) => keep(ctx, API, this, Thing::Solid(Solid { look, color }), out),
        Err(raised) => Ok(raised),
    }
}

/// ID2D1RenderTarget::CreateGradientStopCollection。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の並びか出力先なら `End`
/// - 後: 色の並びを順のまま持つ物を作って S_OK。色が無いか、知らない混ぜ方か外の塗り方なら E_INVALIDARG で、NULL を書く @kani(d2d_stop_collections) @test(sake::guests d2dbrush::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (u32, Va, u32, u32, u32, Va)) -> Result<Reply, End>)]
pub(super) fn create_gradient_stop_collection(ctx: &mut Ctx<'_, '_, D2d1>, (this, from, count, gamma, extend, out): (u32, Va, u32, u32, u32, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::CreateGradientStopCollection";
    target(ctx.dll(), API, this)?;
    given(API, &[from, out])?;
    if !Stops::acceptable(count, gamma, extend) {
        return refuse(ctx, API, out, E_INVALIDARG);
    }
    let mut stops = Vec::new();
    let mut at = from;
    for _ in 0..count {
        match ctx.read_or_raise::<[u32; STOP_WORDS]>(at)? {
            Ok(stop) => stops.push(stop),
            Err(raised) => return Ok(raised),
        }
        at = Va::new(at.get().wrapping_add(STOP_BYTES));
    }
    keep(ctx, API, this, Thing::Stops(Stops { stops, gamma, extend }), out)
}

/// ID2D1RenderTarget::CreateLinearGradientBrush。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、色の並びでないポインタか、NULL の点か出力先なら `End`
/// - 後: 二つの点と記述の値をそのまま持ち、色の並びの参照を一つ持つブラシを作って S_OK @test(sake::guests d2dbrush::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (u32, Va, Va, u32, Va)) -> Result<Reply, End>)]
pub(super) fn create_linear_gradient_brush(ctx: &mut Ctx<'_, '_, D2d1>, (this, line, properties, stops, out): (u32, Va, Va, u32, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::CreateLinearGradientBrush";
    target(ctx.dll(), API, this)?;
    given(API, &[line, out])?;
    self::stops(ctx.dll(), API, stops)?;
    let [x, y, right, bottom] = match ctx.read_or_raise::<[u32; 4]>(line)? {
        Ok(line) => reals(line),
        Err(raised) => return Ok(raised),
    };
    match look(ctx, properties)? {
        Ok(look) => keep(ctx, API, this, Thing::Linear(Linear { look, start: [x, y], end: [right, bottom], stops }), out),
        Err(raised) => Ok(raised),
    }
}

/// ID2D1Brush::SetOpacity。
///
/// # 契約
/// - 拒む: その物のポインタでなければ `End`
/// - 後: 濃さをそのまま持つ (負、NaN、無限大も) @test(sake::guests d2dbrush::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (u32, Real)) -> Result<Reply, End>)]
pub(super) fn set_opacity(ctx: &mut Ctx<'_, '_, D2d1>, (this, opacity): (u32, Real)) -> Result<Reply, End> {
    const API: &str = "ID2D1Brush::SetOpacity";
    set_look(ctx, API, this, |look| look.opacity = opacity)
}

/// ID2D1Brush::SetTransform。
///
/// # 契約
/// - 拒む: その物のポインタでないか、NULL の番地なら `End`
/// - 後: 行列をそのまま持つ @test(sake::guests d2dbrush::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (u32, Va)) -> Result<Reply, End>)]
pub(super) fn set_transform(ctx: &mut Ctx<'_, '_, D2d1>, (this, matrix): (u32, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1Brush::SetTransform";
    given(API, &[matrix])?;
    match ctx.read_or_raise::<[u32; 6]>(matrix)? {
        Ok(matrix) => set_look(ctx, API, this, |look| look.matrix = reals(matrix)),
        Err(raised) => Ok(raised),
    }
}

/// ID2D1Brush::GetOpacity。
///
/// # 契約
/// - 拒む: その物のポインタでなければ `End`
/// - 後: 濃さ (ST(0)) @test(sake::guests d2dbrush::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (u32,)) -> Result<Reply, End>)]
pub(super) fn get_opacity(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (u32,)) -> Result<Reply, End> {
    const API: &str = "ID2D1Brush::GetOpacity";
    Ok(Reply::ReturnSingle(look_of(ctx.dll(), API, this)?.opacity.bits()))
}

/// ID2D1Brush::GetTransform。
///
/// # 契約
/// - 拒む: その物のポインタでないか、NULL の番地なら `End`
/// - 後: 6 個の数を書く @test(sake::guests d2dbrush::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (u32, Va)) -> Result<Reply, End>)]
pub(super) fn get_transform(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (u32, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1Brush::GetTransform";
    let matrix = raw(look_of(ctx.dll(), API, this)?.matrix);
    answer(ctx, API, out, &matrix)
}

/// ID2D1SolidColorBrush::SetColor。
///
/// # 契約
/// - 拒む: その物のポインタでないか、NULL の番地なら `End`
/// - 後: 色をそのまま持つ @test(sake::guests d2dbrush::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (u32, Va)) -> Result<Reply, End>)]
pub(super) fn set_color(ctx: &mut Ctx<'_, '_, D2d1>, (this, color): (u32, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1SolidColorBrush::SetColor";
    given(API, &[color])?;
    match ctx.read_or_raise::<[u32; 4]>(color)? {
        Ok(color) => {
            solid(ctx, API, this)?.color = reals(color);
            Ok(Reply::Return(0))
        }
        Err(raised) => Ok(raised),
    }
}

/// ID2D1SolidColorBrush::GetColor。
///
/// # 契約
/// - 拒む: その物のポインタでないか、NULL の番地なら `End`
/// - 後: 赤、緑、青、透けを書いて、書いた番地 @test(sake::guests d2dbrush::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (u32, Va)) -> Result<Reply, End>)]
pub(super) fn get_color(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (u32, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1SolidColorBrush::GetColor";
    let color = raw(solid(ctx, API, this)?.color);
    structure(ctx, API, out, &color)
}

/// ID2D1LinearGradientBrush::SetStartPoint。
///
/// # 契約
/// - 拒む: その物のポインタでなければ `End`
/// - 後: 始めの点をそのまま持つ @test(sake::guests d2dbrush::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (u32, Real, Real)) -> Result<Reply, End>)]
pub(super) fn set_start_point(ctx: &mut Ctx<'_, '_, D2d1>, (this, x, y): (u32, Real, Real)) -> Result<Reply, End> {
    const API: &str = "ID2D1LinearGradientBrush::SetStartPoint";
    linear(ctx, API, this)?.start = [x, y];
    Ok(Reply::Return(0))
}

/// ID2D1LinearGradientBrush::GetStartPoint。
///
/// # 契約
/// - 拒む: その物のポインタでないか、NULL の番地なら `End`
/// - 後: 始めの点を書いて、書いた番地 @test(sake::guests d2dbrush::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (u32, Va)) -> Result<Reply, End>)]
pub(super) fn get_start_point(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (u32, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1LinearGradientBrush::GetStartPoint";
    let point = raw(linear(ctx, API, this)?.start);
    structure(ctx, API, out, &point)
}

/// ID2D1LinearGradientBrush::SetEndPoint。
///
/// # 契約
/// - 拒む: その物のポインタでなければ `End`
/// - 後: 終わりの点をそのまま持つ @test(sake::guests d2dbrush::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (u32, Real, Real)) -> Result<Reply, End>)]
pub(super) fn set_end_point(ctx: &mut Ctx<'_, '_, D2d1>, (this, x, y): (u32, Real, Real)) -> Result<Reply, End> {
    const API: &str = "ID2D1LinearGradientBrush::SetEndPoint";
    linear(ctx, API, this)?.end = [x, y];
    Ok(Reply::Return(0))
}

/// ID2D1LinearGradientBrush::GetEndPoint。
///
/// # 契約
/// - 拒む: その物のポインタでないか、NULL の番地なら `End`
/// - 後: 終わりの点を書いて、書いた番地 @test(sake::guests d2dbrush::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (u32, Va)) -> Result<Reply, End>)]
pub(super) fn get_end_point(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (u32, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1LinearGradientBrush::GetEndPoint";
    let point = raw(linear(ctx, API, this)?.end);
    structure(ctx, API, out, &point)
}

/// ID2D1LinearGradientBrush::GetGradientStopCollection。
///
/// # 契約
/// - 拒む: その物のポインタでないか、NULL の番地なら `End`
/// - 後: 色の並びの参照を一つ増やしてポインタを書く @test(sake::guests d2dbrush::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (u32, Va)) -> Result<Reply, End>)]
pub(super) fn get_gradient_stop_collection(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (u32, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1LinearGradientBrush::GetGradientStopCollection";
    given(API, &[out])?;
    let stops = linear(ctx, API, this)?.stops;
    hand_over(ctx, API, stops, out, Reply::Return(0))
}

/// ID2D1GradientStopCollection::GetGradientStopCount。
///
/// # 契約
/// - 拒む: その物のポインタでなければ `End`
/// - 後: 色の数 @test(sake::guests d2dbrush::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (u32,)) -> Result<Reply, End>)]
pub(super) fn get_gradient_stop_count(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (u32,)) -> Result<Reply, End> {
    const API: &str = "ID2D1GradientStopCollection::GetGradientStopCount";
    Ok(Reply::Return(length(stops(ctx.dll(), API, this)?.stops.len())?))
}

/// ID2D1GradientStopCollection::GetGradientStops。
///
/// # 契約
/// - 拒む: その物のポインタでないか、NULL の番地なら `End`
/// - 後: 初めの `count` 色を順に書く。持つ色より後の欄は変えない @test(sake::guests d2dbrush::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (u32, Va, u32)) -> Result<Reply, End>)]
pub(super) fn get_gradient_stops(ctx: &mut Ctx<'_, '_, D2d1>, (this, out, count): (u32, Va, u32)) -> Result<Reply, End> {
    const API: &str = "ID2D1GradientStopCollection::GetGradientStops";
    let held = &stops(ctx.dll(), API, this)?.stops;
    let words = held.get(..crate::guest::host_len(count).min(held.len())).unwrap_or(held).concat();
    answer(ctx, API, out, &words)
}

/// ID2D1GradientStopCollection::GetColorInterpolationGamma。
///
/// # 契約
/// - 拒む: その物のポインタでなければ `End`
/// - 後: 混ぜ方 @test(sake::guests d2dbrush::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (u32,)) -> Result<Reply, End>)]
pub(super) fn get_color_interpolation_gamma(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (u32,)) -> Result<Reply, End> {
    const API: &str = "ID2D1GradientStopCollection::GetColorInterpolationGamma";
    Ok(Reply::Return(stops(ctx.dll(), API, this)?.gamma))
}

/// ID2D1GradientStopCollection::GetExtendMode。
///
/// # 契約
/// - 拒む: その物のポインタでなければ `End`
/// - 後: 範囲の外の塗り方 @test(sake::guests d2dbrush::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (u32,)) -> Result<Reply, End>)]
pub(super) fn get_extend_mode(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (u32,)) -> Result<Reply, End> {
    const API: &str = "ID2D1GradientStopCollection::GetExtendMode";
    Ok(Reply::Return(stops(ctx.dll(), API, this)?.extend))
}
