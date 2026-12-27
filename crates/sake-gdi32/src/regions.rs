//! GDI の領域の表の行。処理は [`sake_gdi32_core::regions`]。

use sake::end::End;
use sake::win::api::{Api, api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;

use sake_gdi32_core::regions::Regions;
pub use sake_gdi32_core::regions::make::Shaping;
use sake_gdi32_core::regions::query::Asking;
use sake_gdi32_core::regions::{make, query};

use crate::cases::Gdi32Case;
use crate::mapping::bits;
use crate::surface::Held;
use crate::{Gdi, Hgdi, Object};

pub use sake_gdi32_core::regions::{COMPLEXREGION, NULLREGION, SIMPLEREGION, complexity, ordered_box};
pub use sake_raster::gdi::region::{Mode, combine_scanline};

/// 領域の関数。
pub static APIS: [Api; 16] = [
    api!(Gdi32, "CreateEllipticRgn", pure(table) make::create_elliptic_rgn),
    api!(Gdi32, "CreateEllipticRgnIndirect", pure(shaping) make::create_elliptic_rgn_indirect),
    api!(Gdi32, "CreateRectRgn", pure(table) make::create_rect_rgn),
    api!(Gdi32, "CreateRoundRectRgn", pure(table) make::create_round_rect_rgn),
    api!(Gdi32, "SetRectRgn", pure(table) query::set_rect_rgn),
    api!(Gdi32, "CreateRectRgnIndirect", pure(shaping) make::create_rect_rgn_indirect),
    api!(Gdi32, "CombineRgn", pure(asking) query::combine_rgn),
    api!(Gdi32, "PtInRegion", pure(asking) query::pt_in_region),
    api!(Gdi32, "RectInRegion", pure(shaping) query::rect_in_region),
    api!(Gdi32, "OffsetRgn", pure(table) query::offset_rgn),
    api!(Gdi32, "EqualRgn", pure(table) query::equal_rgn),
    api!(Gdi32, "GetRegionData", pure(shaping) query::get_region_data),
    api!(Gdi32, "GetRgnBox", pure(shaping) query::get_rgn_box),
    api!(Gdi32, "CreatePolygonRgn", pure(shaping) make::create_polygon_rgn),
    api!(Gdi32, "CreatePolyPolygonRgn", pure(shaping) make::create_poly_polygon_rgn),
    api!(Gdi32, "ExtCreateRegion", pure(shaping) make::ext_create_region),
];

/// 領域のオブジェクトを登録する (パスから作る領域)。
pub(super) fn insert_region(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, region: impl Into<Held>) -> Result<u32, End> {
    Ok(ctx.dll_mut().insert(Object::Region(region.into())).ok_or(unsupported(api, Gdi32Case::HandlesExhausted))?.0)
}

/// 領域のオブジェクトの表。
fn table<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> &'a mut dyn Regions {
    ctx.dll_mut()
}

/// 領域のオブジェクトの表と、呼んだプログラムの幅。
fn asking<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> Asking<'a> {
    let bits = bits(ctx);
    Asking { regions: ctx.dll_mut(), bits }
}

/// 領域のオブジェクトの表とゲストのメモリ。
fn shaping<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> Shaping<'a> {
    let (process, bits) = (ctx.core().process, bits(ctx));
    let (gdi, _, _, env) = ctx.layers();
    Shaping { regions: gdi, guest: Guest::new(env, process), bits }
}

impl Regions for Gdi {
    fn region(&self, handle: Hgdi) -> Option<&Held> {
        Gdi::region(self, handle)
    }

    fn region_mut(&mut self, handle: Hgdi) -> Option<&mut Held> {
        match self.get_mut(handle) {
            Some(Object::Region(region)) => Some(region),
            _ => None,
        }
    }

    fn add_region(&mut self, region: Held) -> Option<Hgdi> {
        self.insert(Object::Region(region))
    }
}
