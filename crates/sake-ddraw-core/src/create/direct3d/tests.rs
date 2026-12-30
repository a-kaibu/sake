use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::ComObject;

use super::{NewLight, NewMaterial, NewViewport};
use crate::borrow::bench::{OUT, THIS, memory, run, table, word};
use crate::create::Creating as _;
use crate::faces::Direct3dVersion;
use crate::objects::Kind;

const AT: u32 = 0x41;

proptest! {
    #[test]
    fn ddraw_direct3d_objects_start_with_one_reference(owner in any::<u32>()) {
        let mut table = table(Kind::Direct3d { owner, version: Direct3dVersion::Third });
        let memory: &mut BTreeMap<u32, u8> = &mut memory();
        let args = (THIS, OUT, ComObject(0));
        let crate::create::Plan::Make(_, given) = run(&mut table, memory, |state| NewMaterial::plan(state, args)).unwrap() else { panic!("作る") };
        prop_assert_eq!(run(&mut table, memory, |state| NewMaterial::finish(state, given, AT)).unwrap(), 0);
        prop_assert_eq!(word(memory, OUT), AT);
        prop_assert_eq!(table.objects.get(&AT).unwrap().refs, 1);
        prop_assert!(run(&mut table, memory, |state| NewViewport::plan(state, (THIS, OUT, THIS))).is_err());
        prop_assert!(run(&mut table, memory, |state| NewLight::plan(state, (ComObject(AT), OUT, ComObject(0)))).is_err());
    }
}
