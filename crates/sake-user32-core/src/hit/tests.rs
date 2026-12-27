//! 枠の当たりの性質の試験。点を長方形に入れて素直に分けた答えと比べる。

use proptest::prelude::{Just, ProptestConfig, Strategy, any, prop_assert_eq, prop_oneof, proptest};
use sake_raster::geom::{Point, Rect, Size};

use super::{Bounds, Frame, HTBORDER, HTCAPTION, asks, frame_hit};

/// どちらかの枠の種類。
fn kind() -> impl Strategy<Value = Frame> {
    prop_oneof![Just(Frame::Fixed), Just(Frame::Sizing)]
}

/// 縁と題名の欄。
fn bounds() -> impl Strategy<Value = Bounds> {
    (0i32..10, 10i32..40).prop_map(|(border, top)| Bounds { border, top })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 尋ねないのは、題名の欄の内側の長方形 (大きさを変える枠では右へ 1 画素広い) の点だけ。題名の欄より下は必ず尋ねる。
    #[test]
    fn asking_skips_only_the_caption(kind in kind(), bounds in bounds(), width in 0i32..80, x in -5i32..90, y in -5i32..60) {
        let wider = i32::from(kind == Frame::Sizing);
        let caption = Rect { left: bounds.border, top: bounds.border, right: width.saturating_sub(bounds.border).saturating_add(wider), bottom: bounds.top };
        let got = asks(kind, bounds, width, Point { x, y });
        prop_assert_eq!(got == Some(false), caption.contains(Point { x, y }));
        if y >= bounds.top {
            prop_assert_eq!(got, Some(true));
        }
    }

    /// 一番上の行は題名、題名の欄より下は、左右と下の 2 画素を除いた長方形の外だけが縁。他は決まらない。
    #[test]
    fn hits_split_the_window_into_caption_and_border(bounds in bounds(), width in 0i32..80, height in 40i32..90, x in 0i32..80, y in any::<u8>()) {
        let y = i32::from(y % 90);
        let middle = Rect { left: 2, top: bounds.top, right: width.saturating_sub(2), bottom: height.saturating_sub(2) };
        let expected = if y == 0 {
            Some(HTCAPTION)
        } else if y >= bounds.top && !middle.contains(Point { x, y }) {
            Some(HTBORDER)
        } else {
            None
        };
        prop_assert_eq!(frame_hit(bounds, Size { width, height }, Point { x, y }), expected);
    }
}
