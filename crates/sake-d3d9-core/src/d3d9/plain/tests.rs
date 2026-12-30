//! CreateOffscreenPlainSurface。

use proptest::prelude::*;

use super::*;
use crate::d3d9::world::{AT, DEVICE, World};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn only_known_plain_surfaces_are_made(width in 0u32..8, pool in 0u32..4) {
        let mut world = World::with([]);
        let args = (ComObject(DEVICE), Number(width), Number(4), D3dFormat(A8R8G8B8), D3dPool(pool), Va::new(AT), Va::new(0));
        let outcome = PlainSurface::run(world.lent(), args);
        if width == 0 || !matches!(pool, POOL_DEFAULT | POOL_SYSTEMMEM) {
            prop_assert_eq!(outcome.map(|_| ()), Err(refused(D3d9Case::PlainSurface)));
        } else {
            let made = Shape { format: A8R8G8B8, usage: 0, pool, width, height: 4, depth: 1 };
            let asked = matches!(outcome, Ok(Outcome::Make(NewChild { kind: Wanted::Plain(shape), .. }, _)) if shape == made);
            prop_assert!(asked);
        }
    }
}
