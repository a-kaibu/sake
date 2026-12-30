//! 面の状態と記述の性質の試験。

use proptest::prelude::*;
use sake_raster::geom::Size;
use sake_raster::surface::plane::{Format, Plane};

use super::*;

/// 任意の性質。
fn traits() -> impl Strategy<Value = Traits> {
    let option = || proptest::option::of(any::<u32>());
    (any::<u32>(), option(), option(), option(), any::<bool>()).prop_map(|(caps, mipmaps, key, stage, kept)| Traits {
        caps: Caps2 { caps, ..Caps2::default() },
        described: PixelFormat::default(),
        mipmaps,
        key,
        stage,
        kept: if kept { crate::creation::DDSD_KEPT } else { 0 },
    })
}

/// 任意の根の面。
fn surface() -> impl Strategy<Value = Surface> {
    (traits(), any::<u32>(), 1..512_u32, 1..512_u32).prop_map(|(traits, maker, width, height)| {
        let plane = Plane::surface(Size { width, height }, Format::Rgb32).unwrap();
        Surface::new(Owner::borrowed(maker), traits, plane, None, SurfaceVersion::Seventh)
    })
}

proptest! {
    #[test]
    fn ddraw_new_surfaces_hold_nothing(surface in surface()) {
        prop_assert!(surface.locks.is_empty() && surface.palette.is_none() && surface.clipper.is_none());
        prop_assert!(surface.dc.is_none() && surface.zbuf().is_none() && surface.owns_backing);
        prop_assert_eq!(surface.uniqueness, 1);
    }

    #[test]
    fn ddraw_copies_of_surfaces_borrow(surface in surface(), face in any::<u32>()) {
        let copy = surface.duplicate(face, SurfaceVersion::Seventh);
        prop_assert!(!copy.owns_backing && copy.key.is_none() && copy.d3d7.is_none());
        prop_assert_eq!(copy.caps, surface.caps);
        prop_assert_eq!(copy.mipmaps, surface.mipmaps.map(|_| 0));
        prop_assert_eq!(copy.uniqueness, surface.uniqueness);
    }

    #[test]
    fn ddraw_descriptions_flag_what_they_hold(surface in surface(), pointer in any::<u32>()) {
        let desc = describe(&surface, pointer, DescForm::Second);
        prop_assert_eq!(desc.surface, pointer);
        prop_assert_eq!(desc.width, surface.plane.width());
        prop_assert_eq!(desc.flags & DDSD_CKSRCBLT != 0, surface.key.is_some());
        prop_assert_eq!(desc.flags & DDSD_TEXTURESTAGE != 0, surface.stage.is_some());
        prop_assert_eq!(desc.flags & DDSD_HEIGHT == 0, surface.is(DDSCAPS_EXECUTEBUFFER));
        prop_assert_ne!(desc.flags & DDSD_PITCH != 0, desc.flags & DDSD_LINEARSIZE != 0);
    }

    #[test]
    fn ddraw_rewrites_count_up(mut surface in surface(), uniqueness in any::<u32>()) {
        surface.uniqueness = uniqueness;
        surface.rewritten();
        prop_assert_eq!(surface.uniqueness, uniqueness.wrapping_add(1));
    }
}
