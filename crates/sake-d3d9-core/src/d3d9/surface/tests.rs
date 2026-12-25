//! 立体の段の直方体の性質。

use proptest::prelude::*;

use super::{Cuboid, Shape};

/// D3DFMT_A8R8G8B8 の、一辺が `side` で奥行きが `depth` の段。
const fn level(side: u32, depth: u32) -> Shape {
    Shape { format: 21, usage: 0, pool: 0, width: side, height: side, depth }
}

proptest! {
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
}
