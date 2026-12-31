//! 描くときの深度の面の形と、描画を許す矩形。

use sake_num::{Absent, OrAbsent as _};
use sake_raster::geom::{Point, Size};
use sake_raster::soft3d::output::Deep;
use sake_raster::surface::plane::Rect;
use sake_winapi::step::Halt;

use crate::cases::DdrawCase;
use crate::depth::HalDepth;
use crate::hal::PixelMasks;
use crate::held::Device7;
use crate::surface::Surface;

#[cfg(test)]
mod tests;

/// 描くときに読み書きする深度の面の形式。16 ビット、32 ビット、ステンシル付きの 24 ビットのほかは、描いた値を Windows と比べていない。
///
/// # Errors
///
/// ほかの形式は扱わない使い方。
pub fn drawn_depth(surface: &Surface) -> Result<Deep, Halt> {
    match (surface.described.flags, surface.described.bits) {
        (0x400, 16) => Ok(Deep::Sixteen),
        (0x400, 32) => Ok(Deep::ThirtyTwo),
        (0x4400, 32) if surface.described.masks == [8, 0xffff_ff00, 0xff, 0] => Ok(Deep::Stenciled),
        _ => Err(Halt::Refused(DdrawCase::DrawnDepthFormat.into())),
    }
}

/// HAL の装置が描くときに読み書きする深度の面の形。
#[must_use]
pub const fn hal_depth(surface: &Surface) -> Option<HalDepth> {
    HalDepth::of(PixelMasks { flags: surface.described.flags, four_cc: surface.described.four_cc, bits: surface.described.bits, masks: surface.described.masks })
}

impl Device7 {
    /// ビューポートの、描画を許す矩形。表せない大きさは空。
    #[must_use]
    pub fn view_rect(&self) -> Rect {
        let [x, y, width, height, _, _] = self.viewport;
        Rect::at(Point { x, y }, Size { width, height }).absent(Absent::OutOfRange, Rect { left: 0, top: 0, right: 0, bottom: 0 })
    }
}
