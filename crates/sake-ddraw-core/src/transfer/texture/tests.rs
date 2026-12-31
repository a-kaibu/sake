use proptest::prelude::*;
use sake_winapi::args::{ComObject, Flags};
use sake_winapi::step::{Operation as _, Step};

use super::{DeviceLoad, TextureLoad};
use crate::borrow::bench::{DATA, THIS, memory, run, surface, table};
use crate::codes::{DD_OK, DDERR_INVALIDOBJECT};
use crate::faces::SurfaceVersion;
use crate::objects::Kind;

proptest! {
    #[test]
    fn ddraw_texture_loads_need_textures(caps: u32) {
        let mut table = table(Kind::Surface(Box::new(surface(caps & !crate::creation::DDSCAPS_TEXTURE, SurfaceVersion::Seventh))));
        let mut memory = memory();
        let none = run(&mut table, &mut memory, |state| TextureLoad::start(state, (THIS, ComObject(0)))).unwrap();
        prop_assert!(matches!(none, Step::Done(answer) if answer.value == DDERR_INVALIDOBJECT));
        let plain = run(&mut table, &mut memory, |state| TextureLoad::start(state, (THIS, THIS)));
        let refused = plain.map_or(true, |step| matches!(step, Step::Done(answer) if answer.value != DD_OK));
        prop_assert!(refused);
        let device = run(&mut table, &mut memory, |state| DeviceLoad::start(state, (THIS, THIS, DATA, THIS, DATA, Flags(0))));
        prop_assert!(device.map(drop).is_err());
    }
}
