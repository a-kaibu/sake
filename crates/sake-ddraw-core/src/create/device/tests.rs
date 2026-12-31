use proptest::prelude::*;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;

use super::{CreateDevice7, unusable_target};
use crate::borrow::bench::{KEY, OUT, THIS, memory, run, surface, table};
use crate::codes::{DDERR_INVALIDSURFACETYPE, DDERR_NO3D};
use crate::create::{Creating as _, Plan};
use crate::creation::{DDSCAPS_3DDEVICE, DDSCAPS_VIDEOMEMORY};
use crate::devices::Rasterizer;
use crate::faces::SurfaceVersion;
use crate::objects::Kind;

proptest! {
    #[test]
    fn ddraw_targets_need_the_3d_caps(caps in any::<u32>()) {
        let target = surface(caps, SurfaceVersion::Seventh);
        let software = unusable_target(&target, Rasterizer::Rgb);
        let hardware = unusable_target(&target, Rasterizer::Hal);
        if caps & DDSCAPS_3DDEVICE == 0 {
            prop_assert_eq!(software, Some(DDERR_INVALIDSURFACETYPE));
            prop_assert_eq!(hardware, Some(DDERR_INVALIDSURFACETYPE));
        } else {
            prop_assert_eq!(software, None);
            prop_assert_eq!(hardware, (caps & DDSCAPS_VIDEOMEMORY == 0).then_some(DDERR_NO3D));
        }
    }

    #[test]
    fn ddraw_only_direct3d7_creates_its_devices(caps in any::<u32>()) {
        let mut table = table(Kind::Surface(Box::new(surface(caps, SurfaceVersion::Seventh))));
        let planned = run(&mut table, &mut memory(), |state| CreateDevice7::plan(state, (THIS, KEY, Va::new(ComObject(THIS.0).0), OUT)));
        prop_assert!(planned.map(|plan| matches!(plan, Plan::Done(_))).is_err());
    }
}
