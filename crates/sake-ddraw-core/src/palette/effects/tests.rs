use proptest::prelude::*;
use sake_winapi::args::{ComObject, DataLength, Flags, Index};
use sake_winapi::step::{Operation as _, Step};

use super::{SetPaletteEntries, SetSurfacePalette};
use crate::borrow::bench::{DATA, THIS, memory, run, surface, table};
use crate::effects::{Effects, freeing};
use crate::faces::SurfaceVersion;
use crate::objects::Kind;
use crate::release::Free;

proptest! {
    #[test]
    fn ddraw_a_palette_operation_checks_its_object(caps in any::<u32>(), at in any::<u32>()) {
        let mut table = table(Kind::Surface(Box::new(surface(caps, SurfaceVersion::Seventh))));
        let memory = &mut memory();
        let step = run(&mut table, memory, |state| SetSurfacePalette::start(state, (THIS, ComObject(0))));
        let answered = matches!(step, Ok(Step::Done(_)));
        prop_assert!(answered);
        let entries = run(&mut table, memory, |state| SetPaletteEntries::start(state, (THIS, Flags(0), Index(0), DataLength(1), DATA)));
        prop_assert!(entries.is_err());
        let mut effects = Effects::new();
        freeing(Vec::new(), &mut effects);
        freeing(vec![Free::Pages(at)], &mut effects);
        prop_assert_eq!(effects.len(), 1);
    }
}
