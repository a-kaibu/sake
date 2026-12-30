use std::collections::BTreeMap;

use proptest::prelude::*;
use sake_winapi::args::{ComObject, Flags, Index};

use super::{Clip, Target, Texture};
use crate::borrow::bench::{THIS, run, surface, table};
use crate::faces::SurfaceVersion;
use crate::objects::{Kind, Object};
use crate::unlink::Unlinking as _;

const OTHER: ComObject = ComObject(0x41);

proptest! {
    #[test]
    fn ddraw_changing_a_face_of_the_wrong_kind_frees_nothing(caps in any::<u32>()) {
        let mut table = table(Kind::Surface(Box::new(surface(caps, SurfaceVersion::Seventh))));
        let memory = &mut BTreeMap::new();
        let mut freed = Vec::new();
        prop_assert_eq!(run(&mut table, memory, |state| Clip::unlink(state, (THIS, ComObject(0)), &mut freed)).unwrap(), 0);
        prop_assert!(run(&mut table, memory, |state| Target::unlink(state, (THIS, THIS, Flags(0)), &mut freed)).is_err());
        table.objects.insert(OTHER.0, Object { refs: 1, kind: Kind::Surface(Box::new(surface(caps, SurfaceVersion::Seventh))), serial: 1 });
        prop_assert!(run(&mut table, memory, |state| Texture::unlink(state, (THIS, Index(0), OTHER), &mut freed)).is_err());
        prop_assert!(freed.is_empty());
    }
}
