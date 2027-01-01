use super::{Chain, Layout, Read, Skip, Update, Written, copy_area, level_part};
use crate::d3d8::image::{Area, Shape};
use proptest::collection::vec;
use proptest::prelude::{ProptestConfig, any, prop_assert, prop_assert_eq, proptest};
use sake_raster::geom::Rect;

/// D3DFMT_A8。一画素が 1 バイト。
const A8: u32 = 28;

fn shape(width: u32, height: u32) -> Shape {
    Shape { format: A8, usage: 0, pool: 0, samples: 0, width, height, depth: 1 }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// D3DRTYPE_TEXTURE・VOLUMETEXTURE・CUBETEXTURE は 3・4・5。
    #[test]
    fn each_layout_has_its_resource_number(at in 0usize..3) {
        let layouts = [Layout::Flat, Layout::Volume, Layout::Cube];
        prop_assert_eq!(layouts.get(at).map(|layout| layout.resource()), [3, 4, 5].get(at).copied());
    }

    #[test]
    fn a_level_keeps_every_changed_pixel(left in 0u32..63, top in 0u32..63, level in 0u32..6, x in any::<u32>(), y in any::<u32>()) {
        let part = Area { rect: Rect { left, top, right: 64, bottom: 64 }, front: 0, back: 1 };
        let made = level_part(part, level, shape(64, 64));
        prop_assert!(made.is_some());
        if let Some(made) = made {
            // 範囲の画素は、段を一つ下るごとに半分の位置へ移る。
            let (x, y) = (left.max(x & 63), top.max(y & 63));
            let (x, y) = (x >> level, y >> level);
            prop_assert!(made.rect.left <= x && x < made.rect.right);
            prop_assert!(made.rect.top <= y && y < made.rect.bottom);
        }
    }

    #[test]
    fn only_the_changed_area_is_copied(source in vec(1u8..=255, 64), left in 0u32..8, top in 0u32..8, right in 0u32..=8, bottom in 0u32..=8) {
        let rect = Rect { left: left.min(right), top: top.min(bottom), right, bottom };
        let mut into = vec![0; 64];
        let written = Written { pixels: &mut into, shape: shape(8, 8) };
        prop_assert_eq!(copy_area(Read { pixels: &source, shape: shape(8, 8) }, written, Area { rect, front: 0, back: 1 }), Some(()));
        for ((at, copied), from) in (0u32..).zip(&into).zip(&source) {
            let (x, y) = (at & 7, at >> 3);
            let inside = rect.left <= x && x < rect.right && rect.top <= y && y < rect.bottom;
            prop_assert_eq!(*copied, if inside { *from } else { 0 });
        }
    }

    #[test]
    fn the_finer_levels_of_the_source_are_skipped(into in 1u32..6, more in 0u32..4, face in 0u32..6) {
        let from = into.saturating_add(more);
        let chain = |levels: u32| Chain { layout: Layout::Flat, levels, shapes: (0..levels).rev().map(|level| shape(1 << level, 1 << level)).collect() };
        let update = Update { source: chain(from), target: chain(into) };
        prop_assert_eq!(update.skipped(), Some(Skip(more)));
        let pairs: Vec<_> = update.pairs(Skip(more), face).collect();
        prop_assert_eq!(pairs.len(), usize::try_from(into).unwrap_or_default());
        for (step, pair) in (0u32..).zip(pairs) {
            prop_assert_eq!(pair.level, more.saturating_add(step));
            prop_assert_eq!(Some(pair.from), usize::try_from(face.wrapping_mul(from).wrapping_add(more).wrapping_add(step)).ok());
            prop_assert_eq!(Some(pair.into), usize::try_from(face.wrapping_mul(into).wrapping_add(step)).ok());
        }
    }

    #[test]
    fn a_solid_source_may_have_fewer_levels(from in 1u32..6, into in 1u32..6, cube in any::<bool>()) {
        let layout = if cube { Layout::Cube } else { Layout::Volume };
        let chain = |levels: u32| Chain { layout, levels, shapes: (0..levels).map(|level| shape(32 >> level, 32 >> level)).collect() };
        let update = Update { source: chain(from), target: chain(into) };
        prop_assert_eq!(update.skipped(), (from <= into).then_some(Skip(0)));
    }
}
