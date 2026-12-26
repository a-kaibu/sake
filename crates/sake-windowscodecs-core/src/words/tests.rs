//! 語の組の読み方と引数の見方の性質。

use proptest::prelude::*;
use sake_image::Depth;

use super::{Halves, entries, supplied};

proptest! {
    /// 数を二つの語に切って並べ直すと同じ数になり、通るのは正の小さすぎない数だけ。
    #[test]
    fn words_make_the_double_they_were_cut_from(bits: u64) {
        let [a, b, c, d, e, f, g, h] = bits.to_le_bytes();
        let words = Halves { low: u32::from_le_bytes([a, b, c, d]), high: u32::from_le_bytes([e, f, g, h]) };
        prop_assert_eq!(words.double().to_bits(), bits);
        prop_assert_eq!(words.fine(), f64::from_bits(bits) >= f64::EPSILON);
    }

    /// 印の無い引数は何でもよく、印の付いた引数に 0 があれば通らない。
    #[test]
    fn marked_arguments_must_not_be_zero(args in proptest::collection::vec(0_u32..3, 0..8), needed: u32) {
        let zero = args.iter().zip(0_u32..).any(|(&arg, at)| arg == 0 && needed & 1_u32.wrapping_shl(at) != 0);
        prop_assert_eq!(supplied(&args, needed), !zero);
    }

    /// 索引の画素が指せる色の数は、2 のビット数の乗。
    #[test]
    fn a_depth_names_as_many_colors_as_its_bits(at in 0..4_usize) {
        let depth = [Depth::One, Depth::Two, Depth::Four, Depth::Eight][at];
        prop_assert_eq!(entries(depth), 1_usize.wrapping_shl(u32::from(depth.bits())));
    }
}
