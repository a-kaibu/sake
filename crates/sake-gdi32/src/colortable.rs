//! DIB の色表の関数 ([`sake_gdi32_core::colortable`]) が借りる状態。

use sake_gdi32_core::colortable::{Colors, Table};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;

use super::surface::Quad;
use super::{Bitmap, DcState, Gdi, Hgdi};

/// 色表の関数の借りるもの。
pub(crate) fn color_tables<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> Colors<'a> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    Colors { table: gdi, guest: Guest::new(env, process) }
}

impl Table for Gdi {
    fn state(&self, dc: Hgdi) -> Option<&DcState> {
        self.dc_ref(dc)
    }

    fn bitmap(&self, handle: Hgdi) -> Option<&Bitmap> {
        self.bitmap(handle)
    }

    fn palette_mut(&mut self, handle: Hgdi) -> Option<&mut Vec<Quad>> {
        self.palette_mut(handle)
    }
}
