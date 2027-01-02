//! GDI+ の描く先の切り抜きの関数。
//!
//! 切り抜きは装置の画素の集まりで持つ (`sake_gdiplus_rules::clip`)。設定したときの変換と長さの単位で画素にし、
//! 後で変換を替えても動かない (guest/gdipclip.golden)。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_gdiplus_core::clip::calls;

use crate::Gdiplus;
use crate::paint::painting;
use sake_gdiplus_core::paint;

/// 切り抜きの関数が借りる状態。
fn view<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> calls::State<'a> {
    let process = ctx.process();
    let (gdiplus, _, _, env) = ctx.layers();
    let (graphics, paths, regions) = gdiplus.objects.clip_shelf();
    calls::State { graphics, paths, regions, guest: Guest::new(env, process) }
}

/// 切り抜きの関数。
pub static APIS: [Api; 15] = [
    api!(Gdiplus, "GdipGetClipBounds", narrow pure(view) calls::get_clip_bounds),
    api!(Gdiplus, "GdipGetVisibleClipBounds", narrow pure(painting) paint::visible::get_visible_clip_bounds),
    api!(Gdiplus, "GdipIsClipEmpty", narrow pure(view) calls::is_clip_empty),
    api!(Gdiplus, "GdipIsVisibleClipEmpty", narrow pure(painting) paint::visible::is_visible_clip_empty),
    api!(Gdiplus, "GdipGetNearestColor", narrow pure(painting) paint::nearest::get_nearest_color),
    api!(Gdiplus, "GdipIsVisiblePoint", narrow pure(painting) paint::visible::is_visible_point),
    api!(Gdiplus, "GdipIsVisiblePointI", narrow pure(painting) paint::visible::is_visible_point_i),
    api!(Gdiplus, "GdipIsVisibleRect", narrow pure(painting) paint::visible::is_visible_rect),
    api!(Gdiplus, "GdipIsVisibleRectI", narrow pure(painting) paint::visible::is_visible_rect_i),
    api!(Gdiplus, "GdipResetClip", narrow pure(view) calls::reset_clip),
    api!(Gdiplus, "GdipSetClipPath", narrow pure(view) calls::set_clip_path),
    api!(Gdiplus, "GdipSetClipRect", narrow pure(view) calls::set_clip_rect),
    api!(Gdiplus, "GdipSetClipRectI", narrow pure(view) calls::set_clip_rect_i),
    api!(Gdiplus, "GdipSetClipRegion", narrow pure(view) calls::set_clip_region),
    api!(Gdiplus, "GdipTranslateClip", narrow pure(view) calls::translate_clip),
];
