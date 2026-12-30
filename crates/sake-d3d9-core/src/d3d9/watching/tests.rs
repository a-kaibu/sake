//! 測った答えの表と今の時刻から読む方法の性質。

use proptest::prelude::*;

use super::*;
use crate::d3d9::adapter::tests::TABLES;
use crate::d3d9::inquiry::tests::{CHAIN, answer, world};
use crate::d3d9::world::{AT, DEVICE, World};

fn watching(world: &mut World) -> Watching<'_> {
    Watching { calling: world.lent(), tables: &TABLES, now: 1_000_000 }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn the_tables_and_the_clock_are_read(swap in 0u32..2) {
        let mut world = world();
        let (this, out) = (ComObject(DEVICE), Va::new(AT));
        prop_assert_eq!(get_device_caps(watching(&mut world), (this, out)), answer(D3D_OK));
        prop_assert_eq!(world.words::<4>(AT), [7, 7, 7, 5]);
        let shown = get_display_mode(watching(&mut world), (this, Index(swap), out));
        prop_assert_eq!(shown, if swap == 0 { answer(D3D_OK) } else { Err(refused(D3d9Case::BackBufferIndex)) });
        prop_assert_eq!(get_chain_display_mode(watching(&mut world), (ComObject(CHAIN), out)), answer(D3D_OK));
        prop_assert_eq!(world.words::<4>(AT), TABLES.display_mode);
        world.put(AT, &[9, 9]);
        let status = get_raster_status(watching(&mut world), (this, Index(swap), out));
        prop_assert_eq!(status, answer(if swap == 0 { D3D_OK } else { INVALIDCALL }));
        prop_assert_eq!(world.words::<2>(AT) == [9, 9], swap != 0);
        prop_assert_eq!(get_chain_raster_status(watching(&mut world), (ComObject(CHAIN), out)), answer(D3D_OK));
    }
}
