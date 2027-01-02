use proptest::prelude::*;

use super::*;
use crate::fixed3d::format::Format;
use crate::fixed3d::generation::Generation;

proptest! {
    #[test]
    fn the_four_texels_read_together_are_the_ones_read_alone(
        texels in prop::collection::vec(any::<u8>(), 96),
        columns in prop::array::uniform2(-20i32..20),
        rows in prop::array::uniform2(-20i32..20),
        code in prop::sample::select(vec![21u32, 22]),
        address in prop::sample::select(vec![Address::Wrap, Address::Mirror, Address::Clamp, Address::MirrorOnce]),
    ) {
        // 一行に余りのある 5 × 4。
        let level = Level { width: 5, height: 4, pitch: 24, texels: &texels };
        let texture = Texture { level: level.clone(), smaller: Vec::new(), format: Format::of(code).unwrap(), palette: &[], address: [address; 2], border: 0, filter: Filter::Linear, mips: None, body: Body::Flat, subtexel: Generation::Eight, key: None };
        let ([left, right], [top, bottom]) = (columns, rows);
        let alone = [(left, top), (right, top), (left, bottom), (right, bottom)].map(|(column, row)| texture.whole(&level, column, row));
        prop_assert_eq!(texture.quad(&level, [columns, rows]), Some(alone));
    }
}
