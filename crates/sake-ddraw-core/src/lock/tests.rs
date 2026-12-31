use proptest::prelude::*;
use sake_raster::surface::plane::Rect;
use sake_winapi::args::{ComObject, Flags, Handle, Hdc};
use sake_winapi::step::{Operation as _, Step};

use super::dc::{GetDc, ReleaseDc, quad_of_rgb, returnable};
use super::{lock, lock_flags, lockable};
use crate::borrow::bench::{DATA, OUT, THIS, memory, run, surface, table};
use crate::faces::SurfaceVersion;
use crate::objects::Kind;

proptest! {
    #[test]
    fn ddraw_a_lock_stays_inside_its_surface(left in -2i32..6, right in -2i32..6, flags in any::<u32>(), color in any::<u32>()) {
        let full = Rect { left: 0, top: 0, right: 4, bottom: 4 };
        let area = Rect { left, top: 0, right, bottom: 4 };
        prop_assert_eq!(lockable(area, full), 0 <= left && left <= right && right <= 4);
        prop_assert!(!lock_flags(flags | 0x8000_0000));
        prop_assert_eq!(returnable(Some(flags), flags), Ok(()));
        prop_assert_eq!(quad_of_rgb(color).reserved, 0);
        let mut table = table(Kind::Surface(Box::new(surface(0x40, SurfaceVersion::Seventh))));
        let memory = &mut memory();
        let locked = run(&mut table, memory, |state| lock(state, (ComObject(1), DATA, OUT, Flags(0), Handle(0))));
        prop_assert!(locked.is_err());
        let opened = run(&mut table, memory, |state| GetDc::start(state, (THIS, OUT)));
        let asked_or_refused = matches!(opened, Ok(Step::Ask(..) | Step::Done(_)) | Err(_));
        prop_assert!(asked_or_refused);
        let released = run(&mut table, memory, |state| ReleaseDc::start(state, (THIS, Hdc(flags))));
        let done = matches!(released, Ok(Step::Done(_)));
        prop_assert!(done);
    }
}
