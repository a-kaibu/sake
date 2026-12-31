//! 頂点の形 (D3DFVF) の性質: 大きさと、番号の語を重みとして読む形。

#[cfg(test)]
mod layout {
    use proptest::prelude::*;
    use sake_raster::fixed3d::{Layout, fvf_stride};

    proptest! {
        /// 二つの座標の組だけの頂点なら、Direct3D 7 の一頂点のバイト数は形の欄の大きさの和。
        #[test]
        fn strides_are_the_sum_of_the_fields(place in prop::sample::select(vec![2u32, 4]), flags in 0..16u32, sets in 0..=8u32) {
            let fvf = place | flags << 4 | sets << 8;
            prop_assert_eq!(Layout::of(fvf).map(Layout::bytes), Some(fvf_stride(fvf)));
        }

        /// 重みが番号の語にかかるのは、LASTBETA_UBYTE4 の形で、混ぜる重みが形の重みの語の数以上のときだけ。
        #[test]
        fn numbers_are_read_as_a_weight_only_at_the_last_word((place, betas) in prop::sample::select(vec![(6u32, 1u32), (8, 2), (10, 3), (12, 4), (14, 5)]), numbered in any::<bool>(), count in 0..8u32) {
            let layout = Layout::of(place | if numbered { 0x1000 } else { 0 });
            prop_assert_eq!(layout.map(|layout| layout.reads_numbers_as_weight(count)), Some(numbered && count >= betas));
        }
    }
}
