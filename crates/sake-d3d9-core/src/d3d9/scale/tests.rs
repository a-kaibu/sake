//! 拡大と縮小の性質の試験。

use super::{Axis, Filter, blend, scaled};
use proptest::prelude::{any, prop_assert, prop_assert_eq, proptest};

/// 長さ `len` の全体を `made` にする。
fn axis(len: u32, made: u32) -> Axis {
    Axis { start: 0, len, made, whole: len }
}

proptest! {
    #[test]
    fn a_blend_stays_between(near in any::<u8>(), far in any::<u8>(), weight in 0u32..=256) {
        let made = blend(near, far, weight);
        prop_assert!(made >= near.min(far) && made <= near.max(far));
    }

    #[test]
    fn scaling_reads_only_the_surface(pixels in proptest::collection::vec(any::<u8>(), 64), width in 1u32..5, height in 1u32..5, made in 1u32..9, lines in 1u32..9, linear in any::<bool>()) {
        let filter = if linear { Filter::Linear } else { Filter::Point };
        let pitch = width.saturating_mul(4);
        let found = scaled(&pixels, pitch, axis(width, made), axis(height, lines), filter);
        prop_assert_eq!(found.map(|found| found.len()), usize::try_from(made.saturating_mul(lines).saturating_mul(4)).ok());
    }

    #[test]
    fn the_same_size_is_a_copy(pixels in proptest::collection::vec(any::<u8>(), 64), width in 1u32..5, height in 1u32..5, linear in any::<bool>()) {
        let filter = if linear { Filter::Linear } else { Filter::Point };
        let found = scaled(&pixels, width.saturating_mul(4), axis(width, width), axis(height, height), filter);
        let length = usize::try_from(width.saturating_mul(height).saturating_mul(4)).unwrap_or(0);
        prop_assert_eq!(found.as_deref(), pixels.get(..length));
    }
}
