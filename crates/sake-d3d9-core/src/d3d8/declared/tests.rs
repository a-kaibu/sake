use super::{Format, fvf};
use proptest::collection::vec;
use proptest::prelude::{ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, proptest};
use sake_raster::fixed3d::Layout;

/// 浮動小数点の形。
const FLOATS: [Format; 4] = [Format::Float1, Format::Float2, Format::Float3, Format::Float4];

#[test]
fn a_declaration_makes_the_matching_fvf() {
    assert_eq!(fvf(&[(0, Format::Float3), (5, Format::Color), (7, Format::Float2)]), Some(0x142));
    assert_eq!(fvf(&[(0, Format::Float4), (5, Format::Color)]), Some(0x44));
    assert_eq!(fvf(&[(0, Format::Float3), (1, Format::Float2), (3, Format::Float3)]), Some(0x18));
    assert_eq!(fvf(&[(0, Format::Float3), (7, Format::Float1), (8, Format::Float4)]), Some((3 | 2 << 2) << 16 | 0x202));
    assert_eq!(fvf(&[(5, Format::Color)]), None);
    assert_eq!(fvf(&[(0, Format::Float3), (8, Format::Float2)]), None);
    assert_eq!(fvf(&[(0, Format::Float3), (5, Format::Float4)]), None);
}

/// 位置と、色と座標の組を持つ宣言。
fn declared() -> impl Strategy<Value = Vec<(u32, Format)>> {
    (any::<bool>(), any::<bool>(), vec(0usize..4, 0..9)).prop_map(|(normal, diffuse, sets)| {
        let mut elements = vec![(0, Format::Float3)];
        if normal {
            elements.push((3, Format::Float3));
        }
        if diffuse {
            elements.push((5, Format::Color));
        }
        elements.extend((7..).zip(sets).map(|(register, at)| (register, FLOATS[at])));
        elements
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// できた形の頂点のバイト数は、要素の大きさの和。
    #[test]
    fn the_fvf_is_as_long_as_the_elements(elements in declared()) {
        let total: u32 = elements.iter().map(|(_, format)| format.size()).sum();
        match fvf(&elements).and_then(Layout::of) {
            Some(layout) => prop_assert_eq!(layout.bytes(), total),
            None => prop_assert!(elements.len() > 2 + 8 || elements.iter().any(|(register, _)| *register > 14)),
        }
    }

    /// 番号の順でない並びは形にならない。
    #[test]
    fn a_position_is_required(register in 1u32..16, format in 0usize..4) {
        prop_assert!(fvf(&[(register, FLOATS[format])]).is_none());
    }
}
