use proptest::prelude::*;
use sake_winapi::args::Param;
use sake_winapi::step::{Operation as _, Step};

use super::{EnumDevices, EnumDevicesEarly, EnumTextureFormats, EnumTextureFormatsEarly, EnumZBufferFormats, EnumZBufferFormatsEarly, Offered, find_device};
use crate::borrow::bench::{DATA, OUT, THIS, memory, run, table};
use crate::faces::Direct3dVersion;
use crate::objects::Kind;

proptest! {
    #[test]
    fn ddraw_an_old_root_offers_its_devices(context in any::<u32>()) {
        let mut table = table(Kind::Direct3d { owner: 1, version: Direct3dVersion::Third });
        let memory = &mut memory();
        let offered = run(&mut table, memory, |state| Offered::<EnumDevicesEarly>::start(state, (THIS, OUT, Param(context))));
        let asked = matches!(offered, Ok(Step::Ask(..)));
        prop_assert!(asked);
        let seventh = run(&mut table, memory, |state| Offered::<EnumDevices>::start(state, (THIS, OUT, Param(context))));
        let asked = matches!(seventh, Ok(Step::Ask(..)));
        prop_assert!(asked);
        for stopped in [
            run(&mut table, memory, |state| Offered::<EnumTextureFormats>::start(state, (THIS, OUT, Param(context)))).map(|_| ()),
            run(&mut table, memory, |state| Offered::<EnumTextureFormatsEarly>::start(state, (THIS, OUT, Param(context)))).map(|_| ()),
        ] {
            prop_assert!(stopped.is_err());
        }
        let depths = run(&mut table, memory, |state| Offered::<EnumZBufferFormats>::start(state, (THIS, DATA, OUT, Param(context)))).map(|_| ());
        let early = run(&mut table, memory, |state| Offered::<EnumZBufferFormatsEarly>::start(state, (THIS, DATA, OUT, Param(context)))).map(|_| ());
        prop_assert_eq!(depths.is_ok(), early.is_ok());
        let found = run(&mut table, memory, |state| find_device(state, (THIS, DATA, OUT)));
        let settled = matches!(found, Ok(_) | Err(_));
        prop_assert!(settled);
    }
}
