use proptest::prelude::*;
use sake::win::geom::Rect;

use super::{BLANK, FrameLayer};

proptest! {
    /// 合わせた一枚を書き換えて分け戻し、もう一度合わせると、書き換えた一枚になる。
    #[test]
    fn what_is_drawn_on_the_whole_window_is_read_back(left in 0_i32..4, top in 0_i32..4, width in 0_i32..6, height in 0_i32..6, shade in any::<u8>()) {
        let window = Rect { left: 10, top: 20, right: 18, bottom: 27 };
        let (left, top) = (left.saturating_add(10), top.saturating_add(20));
        let client = Rect { left, top, right: left.saturating_add(width).min(window.right), bottom: top.saturating_add(height).min(window.bottom) };
        let (across, down) = client.size();
        let mut canvas = vec![0; sake::guest::host_len(across.saturating_mul(down).saturating_mul(4))];
        let mut layer = FrameLayer::new(window);
        let before = layer.compose(client, &canvas);
        prop_assert!(before.as_chunks::<4>().0.iter().all(|pixel| *pixel == BLANK || *pixel == [0; 4]));
        let drawn: Vec<u8> = (0_u8..56).flat_map(|at| [shade, at, 1, 0]).collect();
        layer.split(client, &mut canvas, &drawn);
        prop_assert_eq!(layer.compose(client, &canvas), drawn);
    }
}
