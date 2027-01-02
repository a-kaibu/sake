//! 切り替えの手の性質。

use sake_raster::geom::Size;
use proptest::prelude::*;

use super::{Change, Move, moves};

proptest! {
    /// 表示モードの知らせは最後で、ウィンドウを覆うのは排他のときだけで、覆えば続けて最前面にする。
    #[test]
    fn announces_last(exclusive in any::<bool>(), width in any::<u32>(), height in any::<u32>(), bits in any::<u32>()) {
        let screen = Size { width, height };
        let done = moves(Change::Mode { exclusive, screen, bits });
        prop_assert_eq!(done.first(), Some(&Move::Switch(screen)));
        prop_assert_eq!(done.last(), Some(&Move::Announce(screen, bits)));
        let covered = done.windows(2).any(|pair| pair == [Move::Cover(screen), Move::Front]);
        prop_assert_eq!(covered, exclusive);
    }
}
