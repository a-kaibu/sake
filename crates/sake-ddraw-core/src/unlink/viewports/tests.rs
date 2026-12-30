use std::collections::BTreeMap;

use proptest::prelude::*;
use sake_winapi::args::ComObject;

use super::{Choose, Delete, DeleteLight, add_light, add_viewport};
use crate::borrow::bench::{THIS, run, table};
use crate::objects::{Kind, Object};
use crate::planes::Owner;
use crate::scene::{Light, Viewport};
use crate::unlink::Unlinking as _;

const LAMP: ComObject = ComObject(0x41);

proptest! {
    #[test]
    fn ddraw_a_light_goes_into_one_viewport_and_comes_back(face in any::<u32>()) {
        let owner = Owner { face, refs: 0 };
        let mut table = table(Kind::Viewport(Box::new(Viewport { owner, device: None, window: None, background: None, lights: Vec::new(), depth: None })));
        table.objects.insert(LAMP.0, Object { refs: 1, kind: Kind::Light(Box::new(Light { owner, words: Vec::new(), viewport: None })), serial: 1 });
        let memory = &mut BTreeMap::new();
        let mut freed = Vec::new();
        prop_assert_eq!(run(&mut table, memory, |state| add_light(state, (THIS, LAMP))).unwrap().value, 0);
        prop_assert_ne!(run(&mut table, memory, |state| add_light(state, (THIS, LAMP))).unwrap().value, 0);
        prop_assert_eq!(run(&mut table, memory, |state| DeleteLight::unlink(state, (THIS, LAMP), &mut freed)).unwrap(), 0);
        prop_assert_eq!(table.objects.get(&LAMP.0).unwrap().refs, 1);
        prop_assert!(run(&mut table, memory, |state| add_viewport(state, (THIS, THIS))).is_err());
        prop_assert!(run(&mut table, memory, |state| Delete::unlink(state, (THIS, THIS), &mut freed)).is_err());
        prop_assert!(run(&mut table, memory, |state| Choose::unlink(state, (THIS, THIS), &mut freed)).is_err());
        prop_assert!(freed.is_empty());
    }
}
