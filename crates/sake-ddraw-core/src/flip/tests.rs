use proptest::prelude::*;
use sake_winapi::args::{ComObject, Flags};

use super::{DDFLIP_WAIT, Flip};
use crate::borrow::bench::{THIS, memory, run, surface, table};
use crate::codes::{DDERR_INVALIDPARAMS, DDERR_NOTFLIPPABLE};
use crate::effects::{Effecting as _, Effects};
use crate::faces::SurfaceVersion;
use crate::objects::Kind;

proptest! {
    #[test]
    fn ddraw_a_lone_surface_does_not_flip(target in any::<u32>()) {
        let mut table = table(Kind::Surface(Box::new(surface(0x40, SurfaceVersion::Seventh))));
        prop_assert_eq!(table.ring(THIS.0).map(|ring| ring.len()), Ok(1));
        let mut effects = Effects::new();
        let flipped = run(&mut table, &mut memory(), |state| Flip::run(state, (THIS, ComObject(target), Flags(DDFLIP_WAIT)), &mut effects));
        prop_assert_eq!(flipped, Ok(DDERR_NOTFLIPPABLE));
        prop_assert!(effects.is_empty());
    }

    #[test]
    fn ddraw_unknown_flip_flags_are_invalid(flags in any::<u32>()) {
        let mut table = table(Kind::Surface(Box::new(surface(0x40, SurfaceVersion::Seventh))));
        let mut effects = Effects::new();
        let flipped = run(&mut table, &mut memory(), |state| Flip::run(state, (THIS, ComObject(0), Flags(flags)), &mut effects));
        let known = flags & !0x0700_0029 == 0;
        prop_assert_eq!(flipped, Ok(if known { DDERR_NOTFLIPPABLE } else { DDERR_INVALIDPARAMS }));
        prop_assert!(effects.is_empty());
    }
}
