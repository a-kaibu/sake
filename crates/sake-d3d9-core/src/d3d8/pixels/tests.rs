//! 画素の読み書きを、面とテクスチャの表で動かす。

use proptest::prelude::*;
use sake_winapi::args::ComObject;

use super::*;
use crate::d3d8::image::POOL_MANAGED;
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
