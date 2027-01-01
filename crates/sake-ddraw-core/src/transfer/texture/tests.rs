use proptest::prelude::*;
use sake_raster::geom::{Point, Size};
use sake_raster::surface::plane::{Cell, Format, Plane, Rect};
use sake_winapi::args::{ComObject, Flags};
use sake_winapi::step::{Operation as _, Step};

use super::region::Region;
use super::{DeviceLoad, Pair, TextureLoad, load_texture};
use crate::borrow::bench::{DATA, THIS, memory, run, surface, table};
use crate::codes::{DD_OK, DDERR_INVALIDOBJECT, E_NOTIMPL};
use crate::faces::SurfaceVersion;
use crate::objects::{Kind, Object};

proptest! {
    #[test]
    fn ddraw_texture_loads_need_textures(caps: u32) {
        let mut table = table(Kind::Surface(Box::new(surface(caps & !crate::creation::DDSCAPS_TEXTURE, SurfaceVersion::Seventh))));
        let mut memory = memory();
        let none = run(&mut table, &mut memory, |state| TextureLoad::start(state, (THIS, ComObject(0)))).unwrap();
        prop_assert!(matches!(none, Step::Done(answer) if answer.value == DDERR_INVALIDOBJECT));
        let plain = run(&mut table, &mut memory, |state| TextureLoad::start(state, (THIS, THIS)));
        let refused = plain.map_or(true, |step| matches!(step, Step::Done(answer) if answer.value != DD_OK));
        prop_assert!(refused);
        let device = run(&mut table, &mut memory, |state| DeviceLoad::start(state, (THIS, THIS, DATA, THIS, DATA, Flags(0))));
        prop_assert!(device.map(drop).is_err());
    }

    #[test]
    fn executed_texture_loads_need_the_same_format(bits: u32) {
        let other = surface(0, SurfaceVersion::Seventh);
        let mut odd = surface(0, SurfaceVersion::Seventh);
        odd.described.bits = bits;
        let mut table = table(Kind::Surface(Box::new(other)));
        table.objects.insert(THIS.0 + 1, Object { refs: 1, kind: Kind::Surface(Box::new(odd)), serial: 1 });
        let mut memory = memory();
        let loaded = run(&mut table, &mut memory, |mut state| load_texture(&mut state, Pair { to: THIS.0, from: THIS.0 + 1 })).unwrap();
        prop_assert_eq!(loaded, if bits == 32 { DD_OK } else { E_NOTIMPL });
    }

    #[test]
    fn load_regions_halve_outwards(left in 0..512_i32, top in 0..512_i32, wide in 1..512_i32, high in 1..512_i32, x in 0..512_i32) {
        let (right, bottom) = (left.saturating_add(wide), top.saturating_add(high));
        let below = (Region { from: Rect { left, top, right, bottom }, at: Point { x, y: x } }).below();
        let twice = |edge: i32| edge.saturating_mul(2);
        prop_assert!(twice(below.from.left) <= left && twice(below.from.right) >= right);
        prop_assert!(twice(below.from.top) <= top && twice(below.from.bottom) >= bottom);
        prop_assert!(twice(below.at.x) <= x && twice(below.at.x).saturating_add(1) >= x);
    }

    #[test]
    fn load_rects_stay_inside_both_planes(left in 0..12_i32, top in 0..12_i32, wide in 1..12_i32, high in 1..12_i32, x in 0..12_i32, blocks: bool) {
        let format = if blocks { Format::Raw(Cell::Block8) } else { Format::Rgb565 };
        let plane = Plane::surface(Size { width: 8, height: 8 }, format).unwrap();
        let region = Region { from: Rect { left, top, right: left.saturating_add(wide), bottom: top.saturating_add(high) }, at: Point { x, y: x } };
        if let Some((from, to)) = region.rects(plane, plane) {
            prop_assert!(plane.contains(from) && plane.contains(to));
            prop_assert_eq!(from.size(), to.size());
        }
    }
}
