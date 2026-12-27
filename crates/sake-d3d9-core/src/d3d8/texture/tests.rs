use super::{Form, Mips, Offsets, Subresource, USAGE_DYNAMIC};
use crate::d3d8::image::{POOL_DEFAULT, Shape, USAGE_RENDERTARGET};
use crate::d3d8::update::Layout;
use proptest::prelude::{ProptestConfig, any, prop_assert, prop_assert_eq, proptest};

/// D3DFMT_A8。一画素が 1 バイトで、行は 4 の倍数に切り上げる。
const A8: u32 = 28;
const LAYOUTS: [Layout; 3] = [Layout::Flat, Layout::Cube, Layout::Volume];

fn form(layout: usize, levels: u32, width: u32, height: u32) -> Form {
    let shape = Shape { format: A8, usage: 0, pool: POOL_DEFAULT, samples: 0, width, height, depth: 1 };
    Form { layout: LAYOUTS[layout % 3], levels, shape }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn levels_end_where_the_longest_side_is_one(width in 1u32..2000, height in 1u32..2000) {
        let all = form(0, 0, width, height).level_count();
        prop_assert!(all.is_some());
        if let Some(all) = all {
            let longest = width.max(height);
            prop_assert_eq!(longest >> all.saturating_sub(1), 1);
            prop_assert_eq!(form(0, all.saturating_add(1), width, height).level_count(), None);
        }
    }

    #[test]
    fn every_face_halves_its_levels(layout in 0usize..3, levels in 1u32..8, width in 1u32..200, height in 1u32..200) {
        let made = form(layout, levels, width, height).shapes(levels);
        let faces = LAYOUTS[layout % 3].faces();
        prop_assert_eq!(u32::try_from(made.len()).ok(), faces.checked_mul(levels));
        for (at, shape) in (0u32..).zip(made) {
            let level = at.checked_rem(levels).unwrap_or_default();
            prop_assert_eq!((shape.width, shape.height), ((width >> level).max(1), (height >> level).max(1)));
        }
    }

    #[test]
    fn only_default_textures_without_dynamic_stay_in_the_host(usage in any::<u32>(), pool in 0u32..4) {
        let mut asked = form(0, 1, 1, 1);
        asked.shape.usage = usage;
        asked.shape.pool = pool;
        prop_assert_eq!(asked.is_hosted(), pool == POOL_DEFAULT && usage & USAGE_DYNAMIC == 0);
        prop_assert_eq!(asked.rendered() != 0, usage & USAGE_RENDERTARGET != 0);
    }

    #[test]
    fn a_level_index_counts_face_by_face(layout in 0usize..3, levels in 1u32..12, face in 0u32..8, level in 0u32..14) {
        let layout = LAYOUTS[layout % 3];
        prop_assert_eq!(layout.faces() == 6, layout == Layout::Cube);
        let index = Mips { layout, levels }.index(Subresource { face, level });
        let inside = face < layout.faces() && level < levels;
        prop_assert_eq!(index.map(|index| u64::try_from(index).unwrap_or_default()), inside.then_some(u64::from(face.wrapping_mul(levels).wrapping_add(level))));
    }

    #[test]
    fn levels_are_placed_back_to_back(levels in 1u32..8, width in 1u32..200, height in 1u32..200, base in any::<u32>()) {
        let shapes = form(0, levels, width, height).shapes(levels);
        let offsets = Offsets::of(&shapes);
        prop_assert!(offsets.is_some());
        if let Some(offsets) = offsets {
            let mut end = 0u32;
            for ((offset, shape), address) in offsets.each.iter().zip(&shapes).zip(offsets.at(base)) {
                prop_assert_eq!(*offset, end);
                prop_assert_eq!(address, base.checked_add(*offset));
                end = end.saturating_add(shape.bytes().unwrap_or_default());
            }
            prop_assert_eq!(offsets.total, end);
        }
    }
}
