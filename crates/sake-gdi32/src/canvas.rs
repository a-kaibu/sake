//! 描画の core が借りる、ビットマップの表とウィンドウの面。

use sake_gdi32_core::canvas::Canvas;

use crate::{Bitmap, Device, Gdi, Hgdi, windowed};

impl Canvas for Gdi {
    fn bitmap(&self, handle: Hgdi) -> Option<&Bitmap> {
        self.bitmap(handle)
    }

    fn device_mut(&mut self, handle: Hgdi) -> Option<&mut Device> {
        self.device_mut(handle)
    }

    fn surfaces(&self) -> &windowed::WindowSurfaces {
        &self.windows
    }

    fn surfaces_mut(&mut self) -> &mut windowed::WindowSurfaces {
        &mut self.windows
    }
}
