use proptest::prelude::*;
use sake_winapi::step::{Operation as _, Step};

use super::{Awaited, QueryDevice, QuerySurface};
use crate::borrow::bench::{DATA, OUT, THIS, memory, poke, run, surface, table, word};
use crate::codes::DD_OK;
use crate::create::{Make, NewFace};
use crate::create::face::Face;
use crate::faces::{DrawVersion, Maker, SurfaceVersion};
use crate::held::Device;
use crate::objects::{Kind, Object};
use crate::planes::Owner;

/// IID_IDirectDrawSurface4。
const SURFACE4: [u8; 16] = sake_num::guid(0x0B2B8630_AD35_11D0_8EA6_00609797EA5B);
const DRAW: u32 = 0x50;

proptest! {
    #[test]
    fn ddraw_surfaces_answer_with_one_face_per_version(at in 0x1000u32.., caps: u32) {
        let mut kept = surface(caps, SurfaceVersion::Seventh);
        kept.owner = Owner::borrowed(DRAW);
        let mut table = table(Kind::Surface(Box::new(kept)));
        table.objects.insert(DRAW, Object { refs: 1, kind: Kind::Device(Box::new(Device::new(DrawVersion::Seventh, Maker::Ex))), serial: 1 });
        let mut memory = memory();
        poke(&mut memory, DATA, &SURFACE4);
        let first = run(&mut table, &mut memory, |state| QuerySurface::start(state, (THIS, DATA, OUT))).unwrap();
        let Step::Ask(Make(face), awaited) = first else { panic!("区画を頼まない") };
        prop_assert_eq!(face, NewFace::Of(Face::Surface { core: THIS.0, version: SurfaceVersion::Fourth }));
        prop_assert!(matches!(awaited, Awaited::Face(_)));
        let second = run(&mut table, &mut memory, |state| QuerySurface::resume(state, awaited, at)).unwrap();
        prop_assert!(matches!(second, Step::Done(_)));
        prop_assert_eq!(word(&mut memory, OUT), at);
        let again = run(&mut table, &mut memory, |state| QuerySurface::start(state, (THIS, DATA, OUT))).unwrap();
        let Step::Done(answer) = again else { panic!("覚えていない") };
        prop_assert_eq!(answer.value, DD_OK);
        prop_assert_eq!(word(&mut memory, OUT), at);
        prop_assert!(run(&mut table, &mut memory, |state| QueryDevice::start(state, (THIS, DATA, OUT))).map(drop).is_err());
    }
}
