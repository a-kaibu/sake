use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, Flags};

use super::{NewClipper, NewPalette};
use crate::borrow::bench::{DATA, OUT, THIS, memory, run, table};
use crate::create::{Creating as _, Plan};
use crate::faces::{DrawVersion, Maker};
use crate::held::Device;
use crate::objects::Kind;

proptest! {
    #[test]
    fn ddraw_clippers_and_palettes_check_before_making(flags in any::<u32>()) {
        let mut table = table(Kind::Device(Box::new(Device::new(DrawVersion::Seventh, Maker::Ex))));
        let memory: &mut BTreeMap<u32, u8> = &mut memory();
        let clipper = run(&mut table, memory, |state| NewClipper::plan(state, (THIS, Flags(flags), OUT, ComObject(0))));
        prop_assert_eq!(clipper.is_ok(), flags == 0);
        let palette = run(&mut table, memory, |state| NewPalette::plan(state, (THIS, Flags(flags), DATA, OUT, ComObject(0))));
        prop_assert!(matches!(palette, Ok(Plan::Done(_) | Plan::Make(..)) | Err(_)));
    }
}
