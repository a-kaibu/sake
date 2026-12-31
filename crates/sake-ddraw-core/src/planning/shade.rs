//! 表示の深さによる、形式を指さない面の形式。

use sake_raster::pixels::Masks;
use sake_raster::surface::plane::Format;

use super::formats::{DDPF_RGB, DISPLAY, colors};
use super::{Body, Pixels, Plan};
use crate::creation::DDSD_PIXELFORMAT;
use crate::display::Depth;
use crate::wire::{PixelFormat, SurfaceDesc};

const DDPF_PALETTEINDEXED8: u32 = 0x20;

/// 深さ `depth` の表示の画素の形式。
const fn display_format(depth: Depth) -> PixelFormat {
    match depth {
        Depth::True => DISPLAY,
        Depth::High => PixelFormat { bits: 16, masks: colors(Masks::RGB565, 0), ..DISPLAY },
        Depth::Indexed => PixelFormat { flags: DDPF_RGB | DDPF_PALETTEINDEXED8, bits: 8, masks: [0; 4], ..DISPLAY },
    }
}

/// 形式を指さない面の形式を、表示の深さのものにした `plan`。
///
/// 実機 (guest/ddfull.golden): 主面と形式を指さない面は、表示モードの形式になる。
#[must_use]
pub fn shaded(plan: Plan, desc: &SurfaceDesc, depth: Depth) -> Plan {
    let body = match plan.body {
        Body::Pixels(pixels) if desc.flags & DDSD_PIXELFORMAT == 0 && pixels.format == Format::Rgb32 => Body::Pixels(Pixels { format: depth.format(), ..pixels }),
        Body::Screen | Body::Commands(_) | Body::Pixels(_) => plan.body,
    };
    let described = if plan.body == Body::Screen || body != plan.body { display_format(depth) } else { plan.described };
    Plan { body, described, ..plan }
}
