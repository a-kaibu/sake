use proptest::prelude::*;
use sake_raster::geom::Size;
use sake_raster::surface::plane::Format;

use super::formats::{DDPF_RGB, DISPLAY, colors, known};
use super::{Body, plan, root_plane, screen, shaded};
use crate::creation::{DDSCAPS_OFFSCREENPLAIN, DDSD_CAPS, DDSD_HEIGHT, DDSD_PIXELFORMAT, DDSD_WIDTH};
use crate::display::Depth;
use sake_raster::pixels::Masks;
use crate::faces::DrawVersion;
use crate::wire::{Caps2, PixelFormat, SurfaceDesc};

proptest! {
    #[test]
    fn ddraw_a_planned_surface_has_a_plane(width in 1u32..64, height in 1u32..64) {
        let desc = SurfaceDesc { flags: 0x1007, caps: Caps2 { caps: 0x40, caps2: 0, caps3: 0, caps4: 0 }, width, height, format: DISPLAY, ..SurfaceDesc::default() };
        let planned = plan(DrawVersion::Seventh, &desc, false);
        let pixels = matches!(planned.map(|plan| plan.body), Ok(Body::Pixels(_)));
        prop_assert!(pixels);
        if let Ok(planned) = planned {
            prop_assert_eq!(planned.traits().caps, planned.caps);
            let plane = root_plane(Size { width: 640, height: 480 }, &planned);
            prop_assert!(plane.is_ok());
        }
        let shown = screen(Size { width: 640, height: 480 });
        prop_assert!(shown.is_ok());
        let row = known(&DISPLAY).map(|row| row.format);
        prop_assert_eq!(row, Some(Format::Rgb32));
        prop_assert_eq!(colors(sake_raster::pixels::Masks::RGB565, 7)[3], 7);
    }
}

proptest! {
    /// 形式を指した記述と、画素を持たない中身は、表示の深さで変わらない。
    #[test]
    fn a_named_format_is_kept(width in 1_u32..64, height in 1_u32..64, depth in proptest::sample::select(vec![Depth::True, Depth::High, Depth::Indexed])) {
        let desc = SurfaceDesc { flags: DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT, width, height, ..SurfaceDesc::default() };
        let mut named = desc;
        named.caps.caps = DDSCAPS_OFFSCREENPLAIN;
        named.format = PixelFormat { flags: DDPF_RGB, bits: 32, masks: colors(Masks::RGB888, 0), ..named.format };
        if let Ok(planned) = plan(DrawVersion::Seventh, &named, false) {
            prop_assert_eq!(shaded(planned, &named, depth), planned);
        }
    }
}
