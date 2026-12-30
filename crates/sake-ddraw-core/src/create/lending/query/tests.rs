use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::ComObject;

use super::{Direct3d, Draw, query_interface_child};
use crate::borrow::bench::{DATA, KEY, OUT, THIS, memory, run, surface, table};
use crate::create::lending::{Found, Lending as _};
use crate::faces::{DrawVersion, Maker, SurfaceVersion};
use crate::held::Device;
use crate::objects::Kind;

proptest! {
    #[test]
    fn ddraw_an_unknown_interface_is_refused(caps in any::<u32>()) {
        let mut table = table(Kind::Device(Box::new(Device::new(DrawVersion::Seventh, Maker::Ex))));
        let memory: &mut BTreeMap<u32, u8> = &mut memory();
        let found = run(&mut table, memory, |mut state| Draw::find(&mut state, (THIS, KEY, OUT))).unwrap();
        prop_assert!(matches!(found, Found::Done(_)));
        prop_assert!(run(&mut table, memory, |mut state| Direct3d::find(&mut state, (THIS, OUT))).is_err());
        prop_assert!(run(&mut table, memory, |state| query_interface_child(state, (THIS, DATA, OUT))).is_err());
        table.objects.get_mut(&THIS.0).unwrap().kind = Kind::Surface(Box::new(surface(caps, SurfaceVersion::Seventh)));
        prop_assert!(run(&mut table, memory, |state| query_interface_child(state, (ComObject(THIS.0), DATA, OUT))).is_err());
    }
}
