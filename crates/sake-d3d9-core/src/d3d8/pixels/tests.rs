//! 画素の読み書きを、面とテクスチャの表で動かす。

use proptest::prelude::*;
use sake_winapi::args::ComObject;

use super::*;
use crate::d3d8::image::{D16_LOCKABLE, POOL_MANAGED};
use crate::d3d8::pipeline::D24S8;
use crate::d3d8::lock::spot::spot;
use crate::d3d8::lock::tests::{PIXELS, SURFACE, world};
use crate::d3d8::update::Layout;

/// 面の画素のバイト数。
const LENGTH: usize = 256;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn stored_pixels_come_back(pixels in proptest::collection::vec(any::<u8>(), LENGTH), hosted in any::<bool>()) {
        let mut world = world(Layout::Flat, POOL_MANAGED);
        world.map(PIXELS, LENGTH);
        if hosted {
            let kind = world.objects.get_mut(&SURFACE.0).map(|object| &mut object.kind);
            if let Some(crate::d3d8::lock::tests::Face::Surface(own)) = kind {
                own.base = None;
                own.host = Some(vec![0; LENGTH]);
            }
        }
        let lent = world.lent();
        let (objects, mut guest) = (lent.objects, lent.guest);
        let found = spot(objects, ComObject(SURFACE.0)).expect("面");
        store(objects, &mut guest, found, pixels.clone()).expect("書く");
        prop_assert_eq!(load(objects, &mut guest, found), Ok(pixels));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn changed_pixels_are_the_stored_ones(before in proptest::collection::vec(any::<u8>(), LENGTH), mask in any::<u8>(), hosted in any::<bool>()) {
        let mut world = world(Layout::Flat, POOL_MANAGED);
        world.map(PIXELS, LENGTH);
        if hosted {
            let kind = world.objects.get_mut(&SURFACE.0).map(|object| &mut object.kind);
            if let Some(crate::d3d8::lock::tests::Face::Surface(own)) = kind {
                own.base = None;
                own.host = Some(vec![0; LENGTH]);
            }
        }
        let lent = world.lent();
        let (objects, mut guest) = (lent.objects, lent.guest);
        let found = spot(objects, ComObject(SURFACE.0)).expect("面");
        store(objects, &mut guest, found, before.clone()).expect("書く");
        change(objects, &mut guest, found, |pixels| {
            for byte in pixels.iter_mut() {
                *byte ^= mask;
            }
            Ok(())
        })
        .expect("書き換える");
        let wanted: Vec<u8> = before.iter().map(|byte| byte ^ mask).collect();
        prop_assert_eq!(load(objects, &mut guest, found), Ok(wanted));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn depths_come_back(depths in proptest::collection::vec(0u32..0x1_0000, 64), lockable in any::<bool>()) {
        let mut world = world(Layout::Flat, POOL_MANAGED);
        world.map(PIXELS, LENGTH);
        let kind = world.objects.get_mut(&SURFACE.0).map(|object| &mut object.kind);
        if let Some(crate::d3d8::lock::tests::Face::Surface(own)) = kind {
            own.shape.format = if lockable { D16_LOCKABLE } else { D24S8 };
            if !lockable {
                own.base = None;
                own.buried = Some(vec![0; 64]);
            }
        }
        // 16 ビットの面はステンシルの桁の上の 16 ビットだけを持つ。
        let given: Vec<u32> = depths.iter().map(|depth| depth << 8).collect();
        let lent = world.lent();
        let (objects, mut guest) = (lent.objects, lent.guest);
        put_depths(objects, &mut guest, SURFACE.0, given.clone()).expect("書く");
        prop_assert_eq!(take_depths(objects, &mut guest, SURFACE.0), Ok(given));
    }
}
