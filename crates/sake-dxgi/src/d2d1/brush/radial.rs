//! 円形グラデーションのブラシの生成と、値の読み書き。塗る色の計算は [`sake_vector::ramp::Ramp::radial`]。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake_save::Save;
use sake_vector::brush::Look;
use sake_vector::real::Real;

use super::{look, stops};
use crate::d2d1::D2d1;
use crate::d2d1::factory::reals;
use crate::d2d1::object::{Thing, given};
use crate::d2d1::target::{keep, target};

/// 円形グラデーションのブラシ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::d2d1) struct RadialBrush {
    /// 濃さと変換。
    pub(in crate::d2d1) look: Look,
    /// 中心。
    pub(in crate::d2d1) center: [Real; 2],
    /// 中心から原点へのずれ。
    pub(in crate::d2d1) offset: [Real; 2],
    /// 横と縦の半径。
    pub(in crate::d2d1) radius: [Real; 2],
    /// 色の並びのポインタ。
    pub(in crate::d2d1) stops: u32,
}

/// ID2D1RenderTarget::CreateRadialGradientBrush。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、色の並びでないポインタか、NULL の値か出力先なら `End`
/// - 後: 中心と原点のずれと半径と記述の値をそのまま持ち、色の並びの参照を一つ持つブラシを作って S_OK。色の並びが NULL なら access violation @test(sake::guests d2dradial::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va, ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn create_radial_gradient_brush(ctx: &mut Ctx<'_, '_, D2d1>, (this, properties, brush_properties, collection, out): (ComObject, Va, Va, ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::CreateRadialGradientBrush";
    target(ctx.dll(), API, this.0)?;
    given(API, &[properties, out])?;
    if collection.0 == 0
        && let Err(raised) = ctx.read_or_raise::<[u32; 1]>(Va::new(0))?
    {
        return Ok(raised);
    }
    stops(ctx.dll(), API, collection.0)?;
    let [x, y, across, down, wide, tall] = match ctx.read_or_raise::<[u32; 6]>(properties)? {
        Ok(words) => reals(words),
        Err(raised) => return Ok(raised),
    };
    match look(ctx, brush_properties)? {
        Ok(look) => {
            let made = RadialBrush { look, center: [x, y], offset: [across, down], radius: [wide, tall], stops: collection.0 };
            keep(ctx, API, this.0, Thing::Radial(made), out)
        }
        Err(raised) => Ok(raised),
    }
}
