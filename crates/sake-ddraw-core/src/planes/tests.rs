//! 持ち主・連鎖・色表の性質。

use proptest::prelude::*;
use proptest::sample::select;
use sake_raster::surface::plane::{Cell, Format};

use super::*;

/// 面と共に消える連鎖の位置かを、位置の名前で数える。
fn chains() -> impl Strategy<Value = (Chain, bool)> {
    let parts = proptest::collection::vec(any::<u32>(), 0..4);
    prop_oneof![
        Just((Chain::None, false)),
        (any::<u32>(), 0..4u32).prop_map(|(next, backs)| (Chain::Front { next, backs }, false)),
        any::<u32>().prop_map(|next| (Chain::Back { next }, true)),
        parts.clone().prop_map(|parts| (Chain::Whole { parts }, false)),
        parts.prop_map(|parts| (Chain::Part { parts }, true)),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn only_backs_and_parts_vanish_with_their_root((chain, vanishes) in chains()) {
        prop_assert_eq!(chain.is_part(), vanishes);
    }

    #[test]
    fn a_borrowed_owner_holds_nothing(face: u32) {
        prop_assert_eq!(Owner::borrowed(face), Owner { face, refs: 0 });
    }

    /// DDPCAPS_8BIT (0x4) の色表だけが、番号の面に付く。
    #[test]
    fn only_256_colour_palettes_fit_indexed_surfaces(depth in select(vec![0x1u32, 0x4, 0x100, 0x200]), other: u32, format in select(vec![Format::Indexed8, Format::Rgb32, Format::Rgb565, Format::Raw(Cell::Bits8)])) {
        let caps = depth | (other & 0x42);
        prop_assert_eq!(Palette::fits(caps, format), depth == 0x4 && format == Format::Indexed8);
    }
}
