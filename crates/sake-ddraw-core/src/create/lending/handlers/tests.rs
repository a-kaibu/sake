use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, Hdc, Index};

use super::{Attached, BackgroundDepth, FromDc, Gdi, MaterialFaces, Texture};
use crate::borrow::bench::{DATA, KEY, OUT, THIS, memory, run, surface, table};
use crate::create::face::Face;
use crate::create::lending::{Found, Lending as _};
use crate::faces::SurfaceVersion;
use crate::objects::Kind;

proptest! {
    #[test]
    fn ddraw_a_lone_surface_has_nothing_to_lend(hdc in any::<u32>(), stage in any::<u32>()) {
        let mut table = table(Kind::Surface(Box::new(surface(0, SurfaceVersion::Seventh))));
        prop_assert!(table.attachments(THIS.0).unwrap().is_empty());
        prop_assert_eq!(table.surface_of_dc(hdc), None);
        let face = Face::Surface { core: THIS.0, version: SurfaceVersion::First };
        prop_assert_eq!(table.known_face(face).unwrap(), None);
        table.add_face(face, 0x41).unwrap();
        prop_assert_eq!(table.known_face(face).unwrap(), Some(0x41));
        let memory: &mut BTreeMap<u32, u8> = &mut memory();
        let found = run(&mut table, memory, |mut state| Attached::find(&mut state, (THIS, KEY, OUT))).unwrap();
        prop_assert!(matches!(found, Found::Done(_)));
        prop_assert!(run(&mut table, memory, |mut state| Gdi::find(&mut state, (THIS, OUT))).is_err());
        prop_assert!(run(&mut table, memory, |mut state| FromDc::find(&mut state, (THIS, Hdc(hdc), OUT))).is_err());
        prop_assert!(run(&mut table, memory, |mut state| MaterialFaces::find(&mut state, (ComObject(0x50), DATA, OUT))).is_err());
        prop_assert!(run(&mut table, memory, |mut state| BackgroundDepth::find(&mut state, (THIS, OUT, KEY))).is_err());
        prop_assert!(run(&mut table, memory, |mut state| Texture::find(&mut state, (THIS, Index(stage), OUT))).is_err());
    }
}
