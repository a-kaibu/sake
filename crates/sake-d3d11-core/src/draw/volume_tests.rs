//! 3D テクスチャの標本できる組の試験。

use super::{Unfit, sampler, texels, unfit_reach, unfit_volume};
use proptest::prelude::{prop_assert_eq, proptest};
use sake_raster::shading::texture::{Reduction, Sampler, Texels};

proptest! {
    /// 3D テクスチャで標本できるのは、塊に縮めない形を、異方性でない重み付きの混ぜで取るときだけ。
    #[test]
    fn volumes_take_only_the_measured_samplers(format in 0u32..120, anisotropy in 1u8..=16, reduction in proptest::sample::select(vec![Reduction::Weighted, Reduction::Minimum, Reduction::Maximum])) {
        let Some(found) = texels(format) else { return Ok(()) };
        let chosen = Sampler { reduction, anisotropy, ..sampler(None).expect("結び付けない取り方") };
        let expected = if matches!(found, Texels::Packed(_)) {
            Some(Unfit::Texture)
        } else if reduction != Reduction::Weighted || anisotropy > 1 {
            Some(Unfit::Sampler)
        } else {
            None
        };
        prop_assert_eq!(unfit_volume(found, &chosen), expected);
        // 立方体の取り方の条件は同じで、テクセルの形は形を作る所で 8 ビットに絞る。
        prop_assert_eq!(unfit_reach(&chosen), (reduction != Reduction::Weighted || anisotropy > 1).then_some(Unfit::Sampler));
    }
}
