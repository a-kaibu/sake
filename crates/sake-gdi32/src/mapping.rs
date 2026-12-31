//! 座標の写像の関数: マッピングモード・グラフィックスモード・伸幅・原点・世界の変換・LPtoDP・DPtoLP・CombineTransform
//! (guest/gdixform.golden)。写像の計算は [`sake_raster::gdi::map`]。
//!
//! この crate の描画は、DC の写像が平行移動だけなら [`Shift`] で装置の座標にする。写せない写像の描画は `Unsupported`。
//! 線と図形は [`sake_gdi32_core::outline`]。

use sake_gdi32_core::measures::displaced;
use sake_gdi32_core::dc::mapping::{self, Maps, origin, transform};
use sake_raster::geom::{Point, Size};
use sake_raster::gdi::map::Bits;

use sake::end::End;
use sake::win::api::{Api, api, unsupported};
use sake::win::step::Guest;
use sake_kernel32_core::word::Word;
use crate::cases::Gdi32Case;
use sake::win::ctx::Ctx;
use crate::surface::Area;
use crate::{DcState, Gdi};

/// 座標の写像の関数。
pub static APIS: [Api; 22] = [
    api!(Gdi32, "SetMapMode", pure(maps) mapping::set_map_mode),
    api!(Gdi32, "GetMapMode", pure(maps) mapping::get_map_mode),
    api!(Gdi32, "SetGraphicsMode", pure(maps) mapping::set_graphics_mode),
    api!(Gdi32, "GetGraphicsMode", pure(maps) mapping::get_graphics_mode),
    api!(Gdi32, "SetWindowExtEx", pure(maps) mapping::set_window_ext_ex),
    api!(Gdi32, "SetViewportExtEx", pure(maps) mapping::set_viewport_ext_ex),
    api!(Gdi32, "GetWindowExtEx", pure(maps) mapping::get_window_ext_ex),
    api!(Gdi32, "GetViewportExtEx", pure(maps) mapping::get_viewport_ext_ex),
    api!(Gdi32, "ScaleWindowExtEx", pure(maps) mapping::scale_window_ext_ex),
    api!(Gdi32, "ScaleViewportExtEx", pure(maps) mapping::scale_viewport_ext_ex),
    api!(Gdi32, "SetViewportOrgEx", pure(maps) origin::set_viewport_org_ex),
    api!(Gdi32, "SetWindowOrgEx", pure(maps) origin::set_window_org_ex),
    api!(Gdi32, "OffsetViewportOrgEx", pure(maps) origin::offset_viewport_org_ex),
    api!(Gdi32, "OffsetWindowOrgEx", pure(maps) origin::offset_window_org_ex),
    api!(Gdi32, "GetViewportOrgEx", pure(maps) origin::get_viewport_org_ex),
    api!(Gdi32, "GetWindowOrgEx", pure(maps) origin::get_window_org_ex),
    api!(Gdi32, "SetWorldTransform", pure(maps) transform::set_world_transform),
    api!(Gdi32, "GetWorldTransform", pure(maps) transform::get_world_transform),
    api!(Gdi32, "ModifyWorldTransform", pure(maps) transform::modify_world_transform),
    api!(Gdi32, "CombineTransform", pure(maps) transform::combine_transform),
    api!(Gdi32, "LPtoDP", pure(maps) transform::lp_to_dp),
    api!(Gdi32, "DPtoLP", pure(maps) transform::dp_to_lp),
];

/// 写像が平行移動だけの DC の、論理の点から装置の点へのずれ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Shift(Point<i64>);

impl Shift {
    /// 論理の点の装置の点。
    pub(crate) fn point(self, x: i32, y: i32) -> Point<i64> {
        displaced(Point { x, y }, self.0)
    }

    /// 論理の点の列の装置の点。
    pub(crate) fn points<const N: usize>(self, points: [(i32, i32); N]) -> [(i64, i64); N] {
        points.map(|(x, y)| self.point(x, y)).map(|Point { x, y }| (x, y))
    }

    /// 論理の矩形 (左・上・右・下) を装置の座標にしたもの。
    pub(crate) fn area(self, [left, top, right, bottom]: [i32; 4]) -> Area {
        let [(left, top), (right, bottom)] = self.points([(left, top), (right, bottom)]);
        Area { left, top, right, bottom }
    }
}

/// DC の写像で、論理の点を装置の点にする写し方。
pub(crate) trait Mapped {
    /// 平行移動だけの写像のずれ。
    fn shift(&self, api: &'static str) -> Result<Shift, End>;
}

impl Mapped for DcState {
    /// 写像が平行移動だけなら、そのずれ。
    ///
    /// # 契約
    /// - 拒む: 伸縮・裏返し・世界の変換のある DC なら `Unsupported`
    /// - 後: 装置の点 = 論理の点 - ウィンドウの原点 + ビューポートの原点 @test(sake::guests gdixform::the_default_host_matches_windows)
    fn shift(&self, api: &'static str) -> Result<Shift, End> {
        self.place().map().shift().map(Shift).ok_or(unsupported(api, Gdi32Case::MappedDrawing))
    }
}

/// # 契約
/// - 後: 動いているプログラムの幅の LPtoDP の丸め @test(sake::guests gdixform::the_default_host_matches_windows)
pub(crate) const fn bits(ctx: &Ctx<'_, '_, Gdi>) -> Bits {
    if ctx.view().is_wide() { Bits::Wide } else { Bits::Narrow }
}

/// 写像の関数の借りる状態。
fn maps<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> Maps<'a> {
    let (process, (width, height)) = (ctx.core().process, ctx.dll().windows.screen().size());
    let word = if ctx.view().is_wide() { Word::Wide } else { Word::Narrow };
    let (gdi, _, _, env) = ctx.layers();
    Maps { dcs: gdi, guest: Guest::new(env, process), screen: Size { width, height }, width: word }
}
