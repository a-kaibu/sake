//! 描画の core が借りる、ビットマップの表とウィンドウの面。

use sake_gdi32_core::brushing::Tile;
use sake_gdi32_core::canvas::Canvas;

use crate::{Bitmap, Brush, DcState, Device, Gdi, Hgdi, Pen, windowed};

impl Canvas for Gdi {
    fn scanned(&mut self) -> &mut sake_gdi32_core::blt::Scanned {
        &mut self.scanned
    }

    fn bitmap(&self, handle: Hgdi) -> Option<&Bitmap> {
        self.bitmap(handle)
    }

    fn device_mut(&mut self, handle: Hgdi) -> Option<&mut Device> {
        self.device_mut(handle)
    }

    fn palette(&self, handle: Hgdi) -> Option<&[u32]> {
        self.palette(handle)
    }

    fn tile(&self, handle: Hgdi) -> Option<&Tile> {
        self.tile(handle)
    }

    fn pen_on(&self, dc: &DcState) -> Option<Pen> {
        self.pen_on(dc)
    }

    fn brush_on(&self, dc: &DcState, handle: Hgdi) -> Option<Brush> {
        self.brush_on(dc, handle)
    }

    fn state_mut(&mut self, handle: Hgdi) -> Option<&mut DcState> {
        self.dc_state_mut(handle)
    }

    fn surfaces(&self) -> &windowed::WindowSurfaces {
        &self.windows
    }

    fn surfaces_mut(&mut self) -> &mut windowed::WindowSurfaces {
        &mut self.windows
    }
}
