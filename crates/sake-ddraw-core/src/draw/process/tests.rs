use proptest::prelude::*;
use sake_winapi::args::{ComObject, DataLength, Flags, Index};
use sake_winapi::guest::Va;

use super::{process_vertices, process_vertices_early, process_vertices_strided};
use crate::borrow::bench::{THIS, memory, run, surface, table};
use crate::faces::SurfaceVersion;
use crate::objects::Kind;

proptest! {
    #[test]
    fn ddraw_process_vertices_needs_vertex_buffers(count: u32, at: u32, flags: u32) {
        let mut table = table(Kind::Surface(Box::new(surface(0, SurfaceVersion::Seventh))));
        let mut memory = memory();
        let before = memory.clone();
        let args = (THIS, Flags(flags), Index(at), DataLength(count), THIS, Index(at), THIS, Flags(flags));
        prop_assert!(run(&mut table, &mut memory, |state| process_vertices(state, args)).is_err());
        prop_assert!(run(&mut table, &mut memory, |state| process_vertices_early(state, args)).is_err());
        let strided = (THIS, Flags(flags), Index(at), DataLength(count), Va::new(at), Flags(flags), ComObject(at), Flags(flags));
        prop_assert!(run(&mut table, &mut memory, |state| process_vertices_strided(state, strided)).is_err());
        prop_assert_eq!(memory, before);
    }
}
