use proptest::prelude::*;
use sake_raster::geom::Point;
use sake_raster::surface::plane::{Format, Plane, Rect};
use sake_winapi::args::{ComObject, Flags, Pixel};
use sake_winapi::step::{Operation as _, Step};

use super::band::{Band, pixels_of};
use super::window::{Drawing, Job};
use super::{Blt, BltFast, Loading, load};
use crate::borrow::bench::{DATA, OUT, THIS, memory, run, surface, table};
use crate::faces::SurfaceVersion;
use crate::objects::Kind;

proptest! {
    #[test]
    fn ddraw_a_blit_without_a_source_surface_stops_or_answers(flags in any::<u32>(), x in 0u32..4, value in any::<u32>()) {
        let mut table = table(Kind::Surface(Box::new(surface(0x40, SurfaceVersion::Seventh))));
        let memory = &mut memory();
        let blitted = run(&mut table, memory, |state| Blt::start(state, (THIS, OUT, ComObject(0), DATA, Flags(flags), DATA)));
        let settled = matches!(blitted, Ok(Step::Done(_) | Step::Ask(..)) | Err(_));
        prop_assert!(settled);
        let fast = run(&mut table, memory, |state| BltFast::start(state, (THIS, Pixel(x), Pixel(x), ComObject(9), DATA, Flags(0x8000_0000))));
        let refused = matches!(fast, Ok(Step::Done(_)));
        prop_assert!(refused);
        let full = Rect { left: 0, top: 0, right: 1, bottom: 1 };
        let loaded = run(&mut table, memory, |state| load(state, Loading { target: THIS.0, source: 9, from: full, to: full }));
        prop_assert!(loaded.is_err());
        let shown = surface(0x40, SurfaceVersion::Seventh);
        let located = Band::locate((1, &shown), Rect { left: 0, top: 0, right: 1, bottom: 1 });
        prop_assert_eq!(located.is_ok(), pixels_of(&shown).is_ok());
        let face = Plane::packed(sake_raster::geom::Size { width: 4, height: 4 }, Format::Rgb32);
        if let Some(face) = face {
            let part = Rect { left: 0, top: 0, right: 1, bottom: 4 };
            let drawing = Drawing { hwnd: 1, face, corner: Point { x: 0, y: 0 }, part, job: Job::Fill(value) };
            prop_assert!(drawing.apply(&mut [0; 64]).is_ok());
        }
    }
}
