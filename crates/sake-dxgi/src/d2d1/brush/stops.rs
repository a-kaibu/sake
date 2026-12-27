//! グラデーションの色の並びの物と、その生成と値を読む方法。色の扱いの判定は [`sake_d2d1_core::stops`]。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::{ComObject, DataLength, EnumNumber};
use sake::win::ctx::Ctx;
use sake_d2d1_core::stops::{Asked, Made, Rejected, State, StopCollections, described};
use sake_save::Save;
use sake_vector::real::Real;

use crate::d2d1::D2d1;
use crate::d2d1::factory::{E_INVALIDARG, answer, length, reals, refuse};
use crate::d2d1::object::{Object, Thing, given, stranger, thing};
use crate::d2d1::target::{keep, target};

/// 色の並びの一つの色 (D2D1_GRADIENT_STOP) の語の数。
const STOP_WORDS: usize = 5;

/// 色の並びの一つの色のバイト数。
const STOP_BYTES: u32 = 20;

/// 最後の混ぜ方 (D2D1_GAMMA_1_0)。
const LAST_GAMMA: u32 = 1;

/// 光の強さで混ぜる混ぜ方 (D2D1_GAMMA_1_0)。
const LINEAR_GAMMA: u32 = 1;

/// 最後の外の塗り方 (D2D1_EXTEND_MODE_MIRROR)。
const LAST_EXTEND: u32 = 2;

/// D2DERR_UNSUPPORTED_OPERATION。
const UNSUPPORTED_OPERATION: u32 = 0x8899_000A;

impl StopCollections for D2d1 {
    fn made(&self, at: u32) -> Option<Made> {
        if let Some(Object::Owned(_, Thing::Stops(stops))) = self.objects.kind_ref(at) { Some(stops.made) } else { None }
    }
}

/// 値を読む方法の借りる状態。
#[flux_rs::spec(fn(&mut Ctx<D2d1>) -> State)]
pub(in crate::d2d1) fn stop_collections<'a>(ctx: &'a mut Ctx<'_, '_, D2d1>) -> State<'a> {
    State { collections: ctx.dll_mut() }
}

/// 番地 `from` から `count` 個の色。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 順のままの色。触れられなければ access violation の答え @test(sake::guests d2dbrush::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Va, u32) -> Result<Result<Vec<[u32; STOP_WORDS]>, Reply>, End>)]
fn read_stops(ctx: &mut Ctx<'_, '_, D2d1>, from: Va, count: u32) -> Result<Result<Vec<[u32; STOP_WORDS]>, Reply>, End> {
    let mut stops = Vec::new();
    let mut at = from;
    for _ in 0..count {
        match ctx.read_or_raise::<[u32; STOP_WORDS]>(at)? {
            Ok(stop) => stops.push(stop),
            Err(raised) => return Ok(Err(raised)),
        }
        at = Va::new(at.get().wrapping_add(STOP_BYTES));
    }
    Ok(Ok(stops))
}

/// 色の並び。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(in crate::d2d1) struct Stops {
    /// 位置と、赤、緑、青、透け。
    pub(in crate::d2d1) stops: Vec<[u32; STOP_WORDS]>,
    /// 作り方。
    pub(in crate::d2d1) made: Made,
    /// 範囲の外の塗り方 (D2D1_EXTEND_MODE)。
    pub(in crate::d2d1) extend: u32,
}

impl Stops {
    /// `count` 色の並びを、混ぜ方 `gamma` と外の塗り方 `extend` で作れるか。
    ///
    /// # 契約
    /// - 後: 色が一つより少なくなく、混ぜ方が 0 か 1、外の塗り方が 0 から 2 なら `true` @kani(d2d_stop_collections) @test(sake::guests d2dbrush::the_default_host_matches_windows)
    pub(in crate::d2d1) const fn acceptable(count: u32, gamma: u32, extend: u32) -> bool {
        count != 0 && gamma <= LAST_GAMMA && extend <= LAST_EXTEND
    }
}

/// 方法 `api` を呼んだ色の並び `this`。
pub(in crate::d2d1) fn stops<'c>(dll: &'c D2d1, api: &'static str, this: u32) -> Result<&'c Stops, End> {
    match thing(dll, api, this)?.1 {
        Thing::Stops(stops) => Ok(stops),
        Thing::Target(_) | Thing::Bitmap(_) | Thing::Solid(_) | Thing::Linear(_) | Thing::Radial(_) | Thing::BitmapBrush(_) | Thing::Shared(_) | Thing::Layer(_) => Err(stranger(api)),
    }
}

/// ID2D1RenderTarget::CreateGradientStopCollection。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の並びか出力先なら `End`
/// - 後: 色の並びを順のまま持つ物を作って S_OK。色が無いか、知らない混ぜ方か外の塗り方なら E_INVALIDARG で、NULL を書く @kani(d2d_stop_collections) @test(sake::guests d2dbrush::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, DataLength, EnumNumber, EnumNumber, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn create_gradient_stop_collection(ctx: &mut Ctx<'_, '_, D2d1>, (this, from, count, gamma, extend, out): (ComObject, Va, DataLength, EnumNumber, EnumNumber, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::CreateGradientStopCollection";
    target(ctx.dll(), API, this.0)?;
    given(API, &[from, out])?;
    if !Stops::acceptable(count.0, gamma.0, extend.0) {
        return refuse(ctx, API, out, E_INVALIDARG);
    }
    let stops = match read_stops(ctx, from, count.0)? {
        Ok(stops) => stops,
        Err(raised) => return Ok(raised),
    };
    keep(ctx, API, this.0, Thing::Stops(Stops { stops, made: Made::Legacy { linear: gamma.0 == LINEAR_GAMMA }, extend: extend.0 }), out)
}

/// ID2D1DeviceContext::CreateGradientStopCollection (1.1)。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の並びか出力先なら `End`
/// - 後: 色の並びを順のまま持つ物を作って S_OK。作れない引数は NULL を書いた [`Rejected`] の HRESULT @test(sake::guests d2dstops1::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, DataLength, EnumNumber, EnumNumber, EnumNumber, EnumNumber, EnumNumber, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn create_in_context(ctx: &mut Ctx<'_, '_, D2d1>, (this, from, count, pre, post, precision, extend, mode, out): (ComObject, Va, DataLength, EnumNumber, EnumNumber, EnumNumber, EnumNumber, EnumNumber, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1DeviceContext::CreateGradientStopCollection";
    target(ctx.dll(), API, this.0)?;
    given(API, &[from, out])?;
    let held = match described(Asked { count: count.0, pre: pre.0, post: post.0, precision: precision.0, extend: extend.0, mode: mode.0 }) {
        Ok(held) => held,
        Err(Rejected::Argument) => return refuse(ctx, API, out, E_INVALIDARG),
        Err(Rejected::Precision) => return refuse(ctx, API, out, UNSUPPORTED_OPERATION),
    };
    let stops = match read_stops(ctx, from, count.0)? {
        Ok(stops) => stops,
        Err(raised) => return Ok(raised),
    };
    keep(ctx, API, this.0, Thing::Stops(Stops { stops, made: Made::Context(held), extend: extend.0 }), out)
}

/// ID2D1GradientStopCollection::GetGradientStopCount。
///
/// # 契約
/// - 拒む: その物のポインタでなければ `End`
/// - 後: 色の数 @test(sake::guests d2dbrush::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn get_gradient_stop_count(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1GradientStopCollection::GetGradientStopCount";
    Ok(Reply::Return(length(stops(ctx.dll(), API, this.0)?.stops.len())?))
}

/// ID2D1GradientStopCollection::GetGradientStops。
///
/// # 契約
/// - 拒む: その物のポインタでないか、NULL の番地なら `End`
/// - 後: 初めの `count` 色を順に書く。持つ色より後の欄は変えない @test(sake::guests d2dbrush::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, DataLength)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn get_gradient_stops(ctx: &mut Ctx<'_, '_, D2d1>, (this, out, count): (ComObject, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "ID2D1GradientStopCollection::GetGradientStops";
    let held = &stops(ctx.dll(), API, this.0)?.stops;
    let words: Vec<u32> = held.iter().take(sake::guest::host_len(count.0)).flatten().copied().collect();
    answer(ctx, API, out, &words)
}

/// ID2D1GradientStopCollection::GetExtendMode。
///
/// # 契約
/// - 拒む: その物のポインタでなければ `End`
/// - 後: 範囲の外の塗り方 @test(sake::guests d2dbrush::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn get_extend_mode(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1GradientStopCollection::GetExtendMode";
    Ok(Reply::Return(stops(ctx.dll(), API, this.0)?.extend))
}

/// ID2D1GradientStopCollection1::GetGradientStops1。
///
/// # 契約
/// - 拒む: その物のポインタでないか、NULL の番地なら `End`
/// - 後: 初めの `count` 色を [`Made::shown`] で順に書く @test(sake::guests d2dstops1::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, DataLength)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn get_gradient_stops1(ctx: &mut Ctx<'_, '_, D2d1>, (this, out, count): (ComObject, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "ID2D1GradientStopCollection1::GetGradientStops1";
    let held = stops(ctx.dll(), API, this.0)?;
    let mut words = Vec::new();
    for [at, red, green, blue, alpha] in held.stops.iter().take(sake::guest::host_len(count.0)) {
        words.push(*at);
        words.extend(held.made.shown(reals([*red, *green, *blue, *alpha])).map(Real::bits));
    }
    answer(ctx, API, out, &words)
}
