use proptest::prelude::*;

use super::*;
use crate::fixed3d::format::Format;
use crate::fixed3d::generation::Generation;

proptest! {
    #[test]
    fn four_samples_are_the_samples_taken_one_by_one(
        texels in prop::collection::vec(any::<u8>(), 80..96),
        at in prop::array::uniform4(prop::array::uniform2(-4.0f64..4.0)),
        border in any::<u32>(),
        code in prop::sample::select(vec![21u32, 22]),
        address in prop::sample::select(vec![Address::Wrap, Address::Mirror, Address::Clamp, Address::MirrorOnce]),
        sums in prop::sample::select(vec![Sums::Floored, Sums::Kept]),
    ) {
        // 一行に余りのある 5 × 4。短いバイトでは下の行が欠ける。
        let level = Level { width: 5, height: 4, pitch: 24, texels: &texels };
        let texture = Texture { level, smaller: Vec::new(), format: Format::of(code).unwrap(), palette: &[], address: [address; 2], border, filter: Filter::Linear, mips: None, body: Body::Flat, subtexel: Generation::Eight, key: None };
        let [u, v] = [0, 1].map(|axis| f64x4::from(at.map(|place| place[axis])));
        let together = texture.four().unwrap().sample([u, v], sums).map(f32x4::to_array);
        for (lane, place) in at.into_iter().enumerate() {
            let alone = texture.linear_sample(place, sums).map(f32::to_bits);
            prop_assert_eq!(together.map(|channel| channel[lane].to_bits()), alone);
        }
    }
}
