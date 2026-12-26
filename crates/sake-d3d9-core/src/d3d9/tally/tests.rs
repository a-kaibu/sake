use proptest::prelude::*;

use super::{Samples, Unwritten, occluded};

proptest! {
    /// 数は描いた分だけ増える。
    #[test]
    fn drawn_pixels_add_up(so_far in any::<u64>(), covered in any::<u64>()) {
        let wide = u128::from(so_far).saturating_add(u128::from(covered)) & u128::from(u64::MAX);
        prop_assert_eq!(u128::from(Samples { so_far, covered }.total()), wide);
    }

    /// 答えは下の 32 ビット。
    #[test]
    fn an_occlusion_query_keeps_the_low_word(drawn in any::<u64>()) {
        prop_assert_eq!(occluded(drawn), drawn.rem_euclid(1 << 32));
    }

    /// 分けて書いても、書いた長さの和だけ進む。
    #[test]
    fn writing_moves_forward(at in any::<u32>(), left in any::<u32>(), wrote in any::<u32>()) {
        let next = Unwritten { at, left }.after(wrote);
        prop_assert_eq!(next.at.wrapping_sub(at), wrote);
        prop_assert!(next.left <= left && (next.left == 0 || next.left.saturating_add(wrote) == left));
    }
}
