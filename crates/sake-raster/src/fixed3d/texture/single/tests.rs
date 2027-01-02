use proptest::prelude::*;

use super::*;
use crate::fixed3d::format::Format;
use crate::fixed3d::generation::Generation;

proptest! {
    /// 足跡と面と小さい段を選ぶ道と同じ値。
    #[test]
    fn a_single_level_samples_as_the_full_path_does(
        texels in prop::collection::vec(any::<u8>(), 64),
        at in prop::array::uniform2(-3.0f64..3.0),
        across in prop::array::uniform2(-8.0f32..8.0),
        code in prop::sample::select(vec![21u32, 22, 23, 26]),
        address in prop::sample::select(vec![Address::Wrap, Address::Mirror, Address::Clamp, Address::Border, Address::MirrorOnce]),
        linear in any::<bool>(),
        floored in any::<bool>(),
    ) {
        let format = Format::of(code).unwrap();
        let filter = if linear { Filter::Linear } else { Filter::Point };
        let level = Level { width: 4, height: 4, pitch: format.bytes().saturating_mul(4), texels: &texels };
        let texture = Texture { level, smaller: Vec::new(), format, palette: &[], address: [address; 2], border: 0x8040_2010, filter, mips: None, body: Body::Flat, subtexel: Generation::Eight, key: None };
        let sums = if floored { Sums::Floored } else { Sums::Kept };
        let full = texture.sample(at, || Footprint { across, down: across }, sums);
        let made = match texture.single() {
            Some(Single::Point) => texture.point_sample(at, sums),
            Some(Single::Linear) => texture.linear_sample(at, sums),
            None => return Err(TestCaseError::fail("一つの段のテクスチャ")),
        };
        prop_assert_eq!(made.map(f32::to_bits), full.map(f32::to_bits));
    }
}
