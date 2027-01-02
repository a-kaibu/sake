//! GDI+ の領域 (GpRegion) の 7 個の関数の表。処理は [`sake_gdiplus_core::region::calls`] にある。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_gdiplus_core::region::calls;

use crate::Gdiplus;

pub(crate) use sake_gdiplus_rules::region::Region;

/// 領域の関数が借りる状態。
fn regions<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> calls::State<'a> {
    let process = ctx.process();
    let arithmetic = crate::arithmetic(ctx);
    let (gdiplus, _, _, env) = ctx.layers();
    let running = gdiplus.running != 0;
    let (made, regions, graphics) = gdiplus.objects.region_shelf();
    calls::State { running, made, regions, graphics, arithmetic, guest: Guest::new(env, process) }
}

/// 領域の関数。
pub static APIS: [Api; 9] = [
    api!(Gdiplus, "GdipCreateRegion", pure(regions) calls::create_region),
    api!(Gdiplus, "GdipCreateRegionRect", pure(regions) calls::create_region_rect),
    api!(Gdiplus, "GdipCreateRegionRectI", pure(regions) calls::create_region_rect_i),
    api!(Gdiplus, "GdipDeleteRegion", pure(regions) calls::delete_region),
    api!(Gdiplus, "GdipGetRegionBounds", narrow pure(regions) calls::get_region_bounds),
    api!(Gdiplus, "GdipGetRegionBoundsI", narrow pure(regions) calls::get_region_bounds_i),
    api!(Gdiplus, "GdipIsEmptyRegion", narrow pure(regions) calls::is_empty_region),
    api!(Gdiplus, "GdipSetEmpty", pure(regions) calls::set_empty),
    api!(Gdiplus, "GdipSetInfinite", pure(regions) calls::set_infinite),
];
