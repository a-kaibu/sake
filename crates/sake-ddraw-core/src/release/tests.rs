use proptest::prelude::*;
use sake_winapi::args::ComObject;

use super::Free;
use crate::attach::{Link, Role};
use crate::borrow::bench::{THIS, surface, table};
use crate::faces::{DrawVersion, Maker, SurfaceVersion};
use crate::held::Device;
use crate::objects::{Kind, Object, Table};
use crate::planes::{Entries, Owner, Palette};

/// DirectDraw の番地は [`THIS`]。
const PALETTE: ComObject = ComObject(0x41);
const FRONT: ComObject = ComObject(0x42);
const BACK: ComObject = ComObject(0x43);

/// DirectDraw と、その参照を `held` 持つ色表。
fn owned_palette(held: u32) -> Table {
    let mut table = table(Kind::Device(Box::new(Device::new(DrawVersion::Seventh, Maker::Ex))));
    table.objects.get_mut(&THIS.0).unwrap().refs = held.wrapping_add(1);
    let palette = Palette { owner: Owner { face: THIS.0, refs: held }, caps: 4, entries: Entries::Colors(Vec::new()) };
    table.objects.insert(PALETTE.0, Object { refs: 1, kind: Kind::Palette(palette), serial: 1 });
    table
}

proptest! {
    #[test]
    fn ddraw_releasing_the_last_reference_returns_what_it_held(held in 0_u32..3, extra in 1_u32..4) {
        let mut table = owned_palette(held);
        prop_assert_eq!(table.children(THIS.0), vec![PALETTE.0]);
        prop_assert!(table.directdraw_mut(THIS.0).is_ok());
        let mut freed = Vec::new();
        prop_assert!(table.release(PALETTE, extra.wrapping_add(1), &mut freed).is_err());
        prop_assert_eq!(table.release(PALETTE, 1, &mut freed).unwrap(), 0);
        prop_assert_eq!(&freed, &[Free::Object(PALETTE.0)]);
        prop_assert_eq!(table.objects.get(&THIS.0).unwrap().refs, 1);
        prop_assert!(table.children(THIS.0).is_empty());
        prop_assert_eq!(table.release(THIS, 1, &mut freed).unwrap(), 0);
        prop_assert!(table.objects.is_empty());
    }

    #[test]
    fn ddraw_unhooking_gives_back_the_reference_of_the_link(refs in 1_u32..4) {
        let mut table = table(Kind::Surface(Box::new(surface(0, SurfaceVersion::Seventh))));
        table.objects.insert(FRONT.0, Object { refs, kind: Kind::Surface(Box::new(surface(0, SurfaceVersion::Seventh))), serial: 1 });
        table.objects.insert(BACK.0, Object { refs: refs.wrapping_add(1), kind: Kind::Surface(Box::new(surface(0, SurfaceVersion::Seventh))), serial: 2 });
        let link = Link { to: BACK.0, counted: true, role: Role::Depth };
        table.surface_mut(FRONT.0).unwrap().links.join(link);
        let mut freed = Vec::new();
        table.unhook(FRONT, link, &mut freed).unwrap();
        prop_assert!(table.surface(FRONT.0).unwrap().links.all().is_empty());
        prop_assert_eq!(table.objects.get(&BACK.0).unwrap().refs, refs);
        prop_assert!(freed.is_empty());
    }
}
