//! ウィンドウの DC が届く所を gdi32 の面の表へ書く。

use sake::win::ctx::Ctx;
use sake_gdi32::surface::Region;
use sake_user32_core::styles::CS_PARENTDC;

use super::surfaces;
use crate::{Hwnd, User};

/// ウィンドウ `hwnd` の描ける所と面を借りる親を gdi32 の面の表へ書き直し (様式を書き換えた後の DC のため)、DC に置くシステムの領域を返す。
pub(super) fn see(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, system: Option<Region>) -> Option<Region> {
    let user = ctx.dll();
    let parent_dc = user.windows.get(&hwnd).and_then(|window| user.local.classes.get(&window.atom)).is_some_and(|class| class.style & CS_PARENTDC != 0);
    let reach = user.windows.dc_reach(hwnd, parent_dc, system);
    let surfaces = surfaces(ctx).1;
    surfaces.lend_to(hwnd, reach.lender);
    surfaces.see(hwnd, reach.seen);
    reach.system
}
