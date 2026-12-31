use proptest::prelude::*;
use sake_winapi::args::{Color, DataLength, Flags, Number, SingleBits};
use sake_winapi::guest::Va;

use super::{DeviceClear, ViewportClear};
use crate::borrow::bench::{DATA, THIS, memory, run, surface, table};
use crate::codes::E_INVALIDARG;
use crate::draw::{Painting as _, Shown};
use crate::faces::SurfaceVersion;
use crate::objects::Kind;

proptest! {
    #[test]
    fn ddraw_clear_checks_flags_first(flags: u32) {
        let mut table = table(Kind::Surface(Box::new(surface(0, SurfaceVersion::Seventh))));
        let mut memory = memory();
        let mut shown = Shown::default();
        let cleared = run(&mut table, &mut memory, |mut state| DeviceClear::paint(&mut state, (THIS, DataLength(0), Va::new(0), Flags(flags), Color(0), SingleBits(0), Number(0)), &mut shown));
        match (flags & !7, flags) {
            (0, 0) => prop_assert_eq!(cleared.ok(), Some(E_INVALIDARG)),
            _ => prop_assert!(cleared.is_err()),
        }
        let viewport = run(&mut table, &mut memory, |mut state| ViewportClear::paint(&mut state, (THIS, DataLength(0), DATA, Flags(flags)), &mut shown));
        prop_assert!(viewport.is_err());
        prop_assert_eq!(shown, Shown::default());
    }
}
