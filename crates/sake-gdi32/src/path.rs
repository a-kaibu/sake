//! DC のパス (gdi32 の `BeginPath`・`EndPath`・`AbortPath`・`CloseFigure`・`GetPath`・`FlattenPath`・`WidenPath`・
//! `SetMiterLimit`・`GetMiterLimit`, guest/gdipath.golden と guest/widenpath.golden)。塗りと輪郭の関数は [`super::draw`] にある。
//!
//! 記録は [`super::draw`] の線と図形の関数と MoveToEx が足す。記録と読み取りの処理は [`sake_gdi32_core::paths`]。

use sake_raster::gdi::path::Bracket;

use crate::draw::drawing_lent;
use super::{Gdi, Hgdi};
use sake_gdi32_core::paths::Paths;
use sake_gdi32_core::paths::calls::{self, Altering, Reading};
use sake_gdi32_core::clipping;
use sake_gdi32_core::paths::{drawing, using};
use sake::win::step::Guest;
use sake::win::api::{Api, api};
use sake::win::args::Hdc;
use sake::win::ctx::Ctx;

/// パスの関数。
pub static APIS: [Api; 14] = [
    api!(Gdi32, "BeginPath", pure(table) calls::begin_path),
    api!(Gdi32, "EndPath", pure(table) calls::end_path),
    api!(Gdi32, "AbortPath", pure(table) calls::abort_path),
    api!(Gdi32, "CloseFigure", pure(table) calls::close_figure),
    api!(Gdi32, "GetPath", pure(reading) calls::get_path),
    api!(Gdi32, "FlattenPath", pure(table) calls::flatten_path),
    api!(Gdi32, "WidenPath", narrow pure(objects) using::widen_path),
    api!(Gdi32, "SetMiterLimit", narrow pure(reading) calls::set_miter_limit),
    api!(Gdi32, "GetMiterLimit", pure(reading) calls::get_miter_limit),
    api!(Gdi32, "StrokePath", narrow pure(drawing_lent) drawing::stroke_path),
    api!(Gdi32, "FillPath", narrow pure(drawing_lent) drawing::fill_path),
    api!(Gdi32, "StrokeAndFillPath", narrow pure(drawing_lent) drawing::stroke_and_fill_path),
    api!(Gdi32, "PathToRegion", narrow pure(objects) using::path_to_region),
    api!(Gdi32, "SelectClipPath", narrow pure(objects) using::select_clip_path),
];

/// 状態の関数が借りる DC の表。
fn table<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> Altering<'a> {
    let bits = crate::mapping::bits(ctx);
    Altering { dcs: ctx.dll_mut(), bits }
}

/// 状態の関数が借りる DC の表とゲストのメモリ。
fn reading<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> Reading<'a> {
    let bits = crate::mapping::bits(ctx);
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    Reading { bits, dcs: gdi, guest: Guest::new(env, process) }
}

/// パスを領域や輪郭にする関数が借りるオブジェクトの表。
fn objects<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> &'a mut dyn clipping::Table {
    ctx.dll_mut()
}

impl Paths for Gdi {
    fn path(&self, dc: Hdc) -> Option<&Bracket> {
        self.dc_ref(Hgdi(dc.0)).map(|dc| &dc.path)
    }

    fn path_mut(&mut self, dc: Hdc) -> Option<&mut Bracket> {
        self.dc_state_mut(Hgdi(dc.0)).map(|dc| &mut dc.path)
    }
}
