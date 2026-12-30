use sake_ordered::BTreeMap;

use proptest::prelude::*;
use sake_winapi::args::{ComObject, Flags};

use super::{Detach, add_attached_surface};
use crate::borrow::bench::{THIS, run, surface, table};
use crate::creation::DDSCAPS_ZBUFFER;
use crate::faces::SurfaceVersion;
use crate::objects::{Kind, Object};
use crate::unlink::Unlinking as _;

const OTHER: ComObject = ComObject(0x41);

proptest! {
    #[test]
    fn ddraw_detaching_gives_back_what_attaching_took(refs in 1_u32..4) {
        let mut table = table(Kind::Surface(Box::new(surface(0, SurfaceVersion::Seventh))));
        table.objects.insert(OTHER.0, Object { refs, kind: Kind::Surface(Box::new(surface(DDSCAPS_ZBUFFER, SurfaceVersion::Seventh))), serial: 1 });
        let memory = &mut BTreeMap::new();
        let added = run(&mut table, memory, |state| add_attached_surface(state, (THIS, OTHER)));
        prop_assert_eq!(added.unwrap().value, 0);
        let mut freed = Vec::new();
        prop_assert_eq!(run(&mut table, memory, |state| Detach::unlink(state, (THIS, Flags(0), OTHER), &mut freed)).unwrap(), 0);
        prop_assert_eq!(table.objects.get(&OTHER.0).unwrap().refs, refs);
        prop_assert!(freed.is_empty());
    }
}
