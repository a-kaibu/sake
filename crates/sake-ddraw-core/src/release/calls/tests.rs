use proptest::prelude::*;
use sake_winapi::args::ComObject;
use sake_winapi::step::{Operation as _, Step};

use super::Release;
use crate::cover::calls::Screenwise;
use crate::borrow::bench::{THIS, memory, run, table};
use crate::faces::{DrawVersion, Maker};
use crate::held::Device;
use crate::objects::Kind;

proptest! {
    #[test]
    fn ddraw_the_last_release_frees_the_object(extra in 0u32..4) {
        let mut table = table(Kind::Device(Box::new(Device::new(DrawVersion::Seventh, Maker::Ex))));
        table.objects.get_mut(&THIS.0).unwrap().refs = extra.wrapping_add(1);
        let memory = &mut memory();
        let step = run(&mut table, memory, |state| Release::start(state, (THIS,))).unwrap();
        prop_assert_eq!(matches!(step, Step::Ask(Screenwise::Free(_), _)), extra == 0);
        prop_assert_eq!(table.objects.contains_key(&THIS.0), extra != 0);
        prop_assert!(run(&mut table, memory, |state| Release::start(state, (ComObject(1),))).is_err());
    }
}
