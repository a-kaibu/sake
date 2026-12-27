use super::{Between, settle};
use crate::d3d8::image::Shape;
use proptest::prelude::{ProptestConfig, prop_assert, prop_assert_eq, proptest};
use sake_raster::geom::Rect;

/// D3DFMT_A8R8G8B8。一画素が 4 バイト。
const A8R8G8B8: u32 = 21;

fn shape(width: u32, height: u32) -> Shape {
    Shape { format: A8R8G8B8, usage: 0, pool: 0, samples: 0, width, height, depth: 1 }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn a_move_stays_inside_both_surfaces(left in -4i32..20, top in -4i32..20, right in -4i32..20, bottom in -4i32..20, x in -4i32..20, y in -4i32..20) {
        let made = settle((Rect { left, top, right, bottom }, (x, y)), Between { from: shape(16, 16), into: shape(8, 8) });
        let source = 0 <= left && left < right && right <= 16 && 0 <= top && top < bottom && bottom <= 16;
        let target = 0 <= x && 0 <= y && x.saturating_add(right.saturating_sub(left)) <= 8 && y.saturating_add(bottom.saturating_sub(top)) <= 8;
        prop_assert_eq!(made.is_some(), source && target);
        if let Some((part, (across, down))) = made {
            prop_assert_eq!((i64::from(part.left), i64::from(part.right)), (i64::from(left).wrapping_mul(4), i64::from(right).wrapping_mul(4)));
            prop_assert_eq!((i64::from(across), i64::from(down)), (i64::from(x).wrapping_mul(4), i64::from(y)));
            prop_assert!(part.top < part.bottom);
        }
    }
}
