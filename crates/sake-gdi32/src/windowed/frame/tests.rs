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

#[test]
fn a_drawn_frame_is_shown_once_and_again_after_it_moves() {
    let window = Rect { left: 0, top: 0, right: 2, bottom: 2 };
    let client = Rect { left: 0, top: 1, right: 2, bottom: 2 };
    let mut layer = FrameLayer::new(window);
    let mut canvas = vec![0; 8];
    // 何も描いていない層は、移しても見せない。
    layer.place(Rect { left: 1, top: 0, right: 3, bottom: 2 });
    assert_eq!(layer.take_unshown(), None);
    layer.place(window);
    let mut whole = layer.compose(client, &canvas);
    whole.splice(0..4, [1, 2, 3, 0]);
    layer.split(client, &mut canvas, &whole);
    assert_eq!(layer.take_unshown(), Some([[1, 2, 3, 255], [0; 4], [0; 4], [0; 4]].concat()));
    assert_eq!(layer.take_unshown(), None);
    // 移せば同じ画素を、大きさを変えれば何も描いていない枠を見せる。
    layer.place(Rect { left: 1, top: 0, right: 3, bottom: 2 });
    assert_eq!(layer.take_unshown(), Some([[1, 2, 3, 255], [0; 4], [0; 4], [0; 4]].concat()));
    layer.place(Rect { left: 1, top: 0, right: 4, bottom: 2 });
    assert_eq!(layer.take_unshown(), Some(vec![0; 24]));
}
