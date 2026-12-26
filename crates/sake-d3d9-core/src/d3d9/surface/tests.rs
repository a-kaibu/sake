//! 立体の段の直方体の性質。

use proptest::prelude::*;

use super::{Cuboid, Shape};
use crate::d3d9::bits::DXT1;

/// D3DFMT_A8R8G8B8 の、一辺が `side` で奥行きが `depth` の段。
const fn level(side: u32, depth: u32) -> Shape {
    Shape { format: 21, usage: 0, pool: 0, width: side, height: side, depth }
}

proptest! {
    /// 写した段は、一画素 4 バイト。収まらない大きさは拒む。
    #[test]
    fn a_shown_copy_takes_four_bytes_a_pixel(width in any::<u32>(), height in any::<u32>()) {
        let shape = Shape { width, height, ..level(1, 1) };
        let wide = u128::from(width).wrapping_mul(u128::from(height)).wrapping_mul(4);
        prop_assert_eq!(shape.shown_bytes(), u32::try_from(wide).ok());
    }

    /// 受けた直方体は段の中にあり、下の段へ写した直方体は元の画素の写る画素を全て含んで段の中にある。
    #[test]
    fn boxes_stay_inside_their_level(words in prop::array::uniform6(0u32..18), down in 0u32..5) {
        let top = level(16, 16);
        let Some(part) = Cuboid::of(words, top) else { return Ok(()) };
        prop_assert!(part.area.right <= 16 && part.area.bottom <= 16 && part.back <= 16);
        let side = (16u32 >> down).max(1);
        let below = part.lowered(down, level(side, side));
        prop_assert!(below.area.right <= side && below.area.bottom <= side && below.back <= side && below.front < below.back);
        for x in part.area.left..part.area.right {
            let at = x >> down;
            prop_assert!(at >= below.area.left && at < below.area.right);
        }
        for z in part.front..part.back {
            let at = z >> down;
            prop_assert!(at >= below.front && at < below.back);
        }
    }

    /// 直方体の行は、直方体にかかる塊のバイトをちょうど覆う。
    #[test]
    fn box_rows_cover_exactly_the_blocks_of_the_box(format in prop::sample::select(vec![21u32, 23, DXT1]), words in prop::array::uniform6(0u32..10)) {
        let shape = Shape { format, ..level(8, 8) };
        let Some(part) = Cuboid::of(words, shape) else { return Ok(()) };
        let (rows, line) = shape.box_rows(part).unwrap();
        let (side, bytes) = shape.cell();
        let (pitch, slice) = (shape.row_bytes().unwrap(), shape.slice_bytes().unwrap());
        let touched: Vec<u32> = rows.iter().flat_map(|start| *start..start.saturating_add(line)).collect();
        let wanted: Vec<u32> = (0..shape.total_bytes().unwrap())
            .filter(|at| {
                let (z, in_slice) = (at.checked_div(slice).unwrap(), at.checked_rem(slice).unwrap());
                let (down, across) = (in_slice.checked_div(pitch).unwrap(), in_slice.checked_rem(pitch).unwrap());
                let (x, y) = (across.checked_div(bytes).unwrap().saturating_mul(side), down.saturating_mul(side));
                z >= part.front && z < part.back && across < shape.line_bytes(shape.width).unwrap() && x >= part.area.left && x < part.area.right && y >= part.area.top && y < part.area.bottom
            })
            .collect();
        prop_assert_eq!(touched, wanted);
    }
}
