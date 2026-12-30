//! ブラシ (単色と線形グラデーション) と色の並び (ID2D1GradientStopCollection) の状態と方法。
//!
//! 値はどれも確かめずにそのまま持つ (guest/d2dbrush.golden)。

use sake_save::Save;
use super::D2d1;
use super::factory::reals;
use super::object::{Thing, given};
use super::target::{keep, target};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake_vector::real::Real;
pub(super) use sake_vector::brush::Look;

pub(in crate::d2d1) mod radial;
pub(in crate::d2d1) mod bitmap;
pub(super) mod stops;
pub(super) mod view;
pub(super) use stops::{Stops, stops, create_gradient_stop_collection};

/// 単色のブラシ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Solid {
    /// 濃さと変換。
    pub(super) look: Look,
    /// 赤、緑、青、透け。
    pub(super) color: [Real; 4],
}

/// 線形グラデーションのブラシ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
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

/// 番地 `from` のブラシの記述 (D2D1_BRUSH_PROPERTIES)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 記述の値。NULL なら濃さ 1 と単位行列、触れられなければ access violation の答え @test(sake::guests d2dbrush::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Va) -> Result<Result<Look, Reply>, End>)]
pub(super) fn look(ctx: &mut Ctx<'_, '_, D2d1>, from: Va) -> Result<Result<Look, Reply>, End> {
    if from.get() == 0 {
        return Ok(Ok(Look::PLAIN));
    }
    Ok(ctx.read_or_raise::<[u32; 7]>(from)?.map(|words| {
        let [opacity, xx, xy, yx, yy, x, y] = reals(words);
        let matrix = [xx, xy, yx, yy, x, y];
        Look { opacity, matrix }
    }))
}

/// ID2D1RenderTarget::CreateSolidColorBrush。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の色か出力先なら `End`
/// - 後: 色と記述の値をそのまま持つブラシを作って S_OK @test(sake::guests d2dbrush::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_solid_color_brush(ctx: &mut Ctx<'_, '_, D2d1>, (this, color, properties, out): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::CreateSolidColorBrush";
    target(ctx.dll(), API, this.0)?;
    given(API, &[color, out])?;
    let color = match ctx.read_or_raise::<[u32; 4]>(color)? {
        Ok(color) => reals(color),
        Err(raised) => return Ok(raised),
    };
    match look(ctx, properties)? {
        Ok(look) => keep(ctx, API, this.0, Thing::Solid(Solid { look, color }), out),
        Err(raised) => Ok(raised),
    }
}

/// ID2D1RenderTarget::CreateLinearGradientBrush。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、色の並びでないポインタか、NULL の点か出力先なら `End`
/// - 後: 二つの点と記述の値をそのまま持ち、色の並びの参照を一つ持つブラシを作って S_OK @test(sake::guests d2dbrush::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va, ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn create_linear_gradient_brush(ctx: &mut Ctx<'_, '_, D2d1>, (this, line, properties, stops, out): (ComObject, Va, Va, ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::CreateLinearGradientBrush";
    target(ctx.dll(), API, this.0)?;
    given(API, &[line, out])?;
    self::stops(ctx.dll(), API, stops.0)?;
    let [x, y, right, bottom] = match ctx.read_or_raise::<[u32; 4]>(line)? {
        Ok(line) => reals(line),
        Err(raised) => return Ok(raised),
    };
    match look(ctx, properties)? {
        Ok(look) => keep(ctx, API, this.0, Thing::Linear(Linear { look, start: [x, y], end: [right, bottom], stops: stops.0 }), out),
        Err(raised) => Ok(raised),
    }
}
