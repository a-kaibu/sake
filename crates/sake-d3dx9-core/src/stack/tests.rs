//! 行列のスタックの性質。

use proptest::collection::vec;
use proptest::prelude::*;
use sake_float::Single;

use super::{aligned, block_bytes, FIRST_CAPACITY, IDENTITY, Levels, Side, composed};
use crate::matrix::{flat, identity, multiply};
use crate::samples::{config, floats, matrix, small};

fn whole() -> impl Strategy<Value = [[i16; 4]; 4]> {
    prop::array::uniform4(prop::array::uniform4(small()))
}

proptest! {
    #![proptest_config(config())]

    /// ブロックは、境をそろえた後の行列が全部入る大きさで、並びの始まりは 16 の倍数。
    #[test]
    fn a_block_holds_the_aligned_matrices(capacity in prop::num::u32::ANY, block in prop::num::u32::ANY) {
        let wide = u64::from(capacity).saturating_mul(64).saturating_add(16);
        prop_assert_eq!(block_bytes(capacity), u32::try_from(wide).ok());
        match aligned(block) {
            Some(base) => prop_assert!(base % 16 == 0 && base >= block && base.wrapping_sub(block) < 16),
            None => prop_assert!(block > u32::MAX - 15),
        }
    }

    /// 段は積んだ数と降ろした数だけ動き、容量は一番深い段が入る最小の 16 の 2 の冪倍になる。
    #[test]
    fn the_stack_grows_by_doubling_and_never_shrinks(steps in vec(prop::bool::weighted(0.8), 0..200)) {
        let mut levels = Levels::default();
        let (mut depth, mut deepest) = (0u32, 0u32);
        for push in steps {
            levels = if push { levels.pushed().expect("表せる") } else { levels.popped() };
            depth = if push { depth.saturating_add(1) } else { depth.saturating_sub(1) };
            deepest = deepest.max(depth);
            prop_assert_eq!(levels.depth, depth);
            prop_assert!(levels.capacity > deepest);
            prop_assert!(levels.capacity == FIRST_CAPACITY || levels.capacity / 2 <= deepest);
            prop_assert!(levels.capacity.is_power_of_two());
        }
    }

    #[test]
    fn the_local_side_is_the_other_order(top in whole(), given in whole()) {
        let (top, given) = (matrix(top), matrix(given));
        prop_assert_eq!(flat(composed(&top, &given, Side::After)).map(Single::bits), flat(multiply(&top, &given)).map(Single::bits));
        prop_assert_eq!(flat(composed(&top, &given, Side::Local)).map(Single::bits), flat(multiply(&given, &top)).map(Single::bits));
        let unit = identity(floats());
        prop_assert_eq!(flat(composed(&top, &unit, Side::After)).map(Single::bits), flat(composed(&top, &unit, Side::Local)).map(Single::bits));
    }
}

#[test]
fn the_identity_words_are_the_identity_matrix() {
    assert_eq!(flat(identity(floats())).map(Single::bits), IDENTITY);
}
