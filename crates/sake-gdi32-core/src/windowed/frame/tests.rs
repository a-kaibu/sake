use proptest::prelude::*;
use sake_geom::Rect;

use super::{BLANK, FrameLayer};

proptest! {
    /// 合わせた一枚を書き換えて分け戻し、もう一度合わせると、書き換えた一枚になる。
    #[test]
    fn what_is_drawn_on_the_whole_window_is_read_back(left in 0_i32..4, top in 0_i32..4, width in 0_i32..6, height in 0_i32..6, shade in any::<u8>()) {
        let window = Rect { left: 10, top: 20, right: 18, bottom: 27 };
        let (left, top) = (left.saturating_add(10), top.saturating_add(20));
        let client = Rect { left, top, right: left.saturating_add(width).min(window.right), bottom: top.saturating_add(height).min(window.bottom) };
        let sake_geom::Size { width: across, height: down } = client.size();
        let mut canvas = vec![0; sake_num::host_len(across.saturating_mul(down).saturating_mul(4))];
        let mut layer = FrameLayer::new(window);
        let all = 0..8 * 7 * 4;
        let before = layer.read(client, &canvas, all.clone());
        prop_assert!(before.as_chunks::<4>().0.iter().all(|pixel| *pixel == BLANK || *pixel == [0; 4]));
        let drawn: Vec<u8> = (0_u8..56).flat_map(|at| [shade, at, 1, 0]).collect();
        prop_assert_eq!(layer.write(client, &mut canvas, 0, &drawn), Some(()));
        prop_assert_eq!(layer.read(client, &canvas, all), drawn);
    }

    /// 一部の範囲に書くと、その範囲だけが変わる。範囲が全体の外なら何も変えない。
    #[test]
    fn a_range_of_the_whole_window_changes_only_itself(start in 0_usize..60, pixels in 0_usize..8) {
        let window = Rect { left: 0, top: 0, right: 8, bottom: 7 };
        let client = Rect { left: 2, top: 2, right: 6, bottom: 6 };
        let (mut canvas, mut layer) = (vec![0; 64], FrameLayer::new(window));
        let all = 0..8 * 7 * 4;
        let mut expected = layer.read(client, &canvas, all.clone());
        let bytes = [9, 8, 7, 0].repeat(pixels);
        let at = start.saturating_mul(4);
        let written = layer.write(client, &mut canvas, at, &bytes);
        if let Some(to) = expected.get_mut(at..at.saturating_add(bytes.len())) {
            to.copy_from_slice(&bytes);
            prop_assert_eq!(written, Some(()));
        } else {
            prop_assert_eq!(written, None);
        }
        prop_assert_eq!(layer.read(client, &canvas, all), expected);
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
    assert_eq!(layer.write(client, &mut canvas, 0, &[1, 2, 3, 0]), Some(()));
    assert_eq!(layer.take_unshown(), Some([[1, 2, 3, 255], [0; 4], [0; 4], [0; 4]].concat()));
    assert_eq!(layer.take_unshown(), None);
    // 移せば同じ画素を、大きさを変えれば何も描いていない枠を見せる。
    layer.place(Rect { left: 1, top: 0, right: 3, bottom: 2 });
    assert_eq!(layer.take_unshown(), Some([[1, 2, 3, 255], [0; 4], [0; 4], [0; 4]].concat()));
    layer.place(Rect { left: 1, top: 0, right: 4, bottom: 2 });
    assert_eq!(layer.take_unshown(), Some(vec![0; 24]));
}

/// 描いた枠の大きさが、見せる前に二度変わっても、描いていない枠を一度見せる。
#[test]
fn a_frame_resized_twice_is_still_shown() {
    let sized = |right| Rect { left: 0, top: 0, right, bottom: 1 };
    let mut layer = FrameLayer::new(sized(1));
    assert_eq!(layer.write(sized(0), &mut [], 0, &[1, 2, 3, 0]), Some(()));
    layer.place(sized(2));
    layer.place(sized(3));
    assert_eq!(layer.take_unshown(), Some(vec![0; 12]));
    assert_eq!(layer.take_unshown(), None);
}
