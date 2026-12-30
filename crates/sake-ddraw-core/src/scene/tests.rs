//! Direct3D の背景の試験。

use proptest::prelude::*;

use super::*;
use crate::objects::Object;

proptest! {
    #[test]
    fn ddraw_backdrops_read_older_faces(at in any::<u32>(), version in prop_oneof![Just(SurfaceVersion::First), Just(SurfaceVersion::Second), Just(SurfaceVersion::Third), Just(SurfaceVersion::Fourth), Just(SurfaceVersion::Seventh)]) {
        let mut table = Table::default();
        let backdrop = Backdrop { face: at };
        prop_assert!(backdrop.readable(&table));
        table.objects.insert(at, Object { refs: 1, kind: Kind::SurfaceFace { core: 0, version }, serial: 0 });
        let newer = matches!(version, SurfaceVersion::Fourth | SurfaceVersion::Seventh);
        prop_assert_eq!(backdrop.readable(&table), !newer);
    }
}
