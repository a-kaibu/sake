//! 枠の当たりの性質の試験。点を長方形に入れて素直に分けた答えと比べる。

use proptest::prelude::{Just, ProptestConfig, Strategy, any, prop_assert_eq, prop_oneof, proptest};
use sake_raster::geom::{Point, Rect, Size};

use super::{Bar, Bounds, Frame, HTBORDER, HTCAPTION, asks, child_hit, frame_hit};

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

/// guest/childcaption.golden の行: 始めの y と、(始めの x, 答え) の並び。
type Rows = [(i32, &'static [(i32, u32)])];

#[test]
fn measured_child_rows_match() {
    let narrow: &Rows = &[
        (0, &[(0, 13), (19, 12), (182, 14)]),
        (8, &[(0, 13), (8, 3), (27, 12), (157, 20), (192, 14)]),
        (9, &[(0, 10), (8, 3), (27, 2), (157, 20), (192, 11)]),
        (30, &[(0, 10), (19, 2), (182, 11)]),
        (31, &[(0, 10), (8, 1), (175, 7), (192, 11)]),
        (112, &[(0, 16), (18, 15), (183, 17)]),
    ];
    let wide: &Rows = &[
        (0, &[(0, 13), (19, 12), (282, 14)]),
        (8, &[(0, 13), (8, 3), (27, 12), (257, 20), (292, 14)]),
        (9, &[(0, 10), (8, 3), (27, 2), (257, 20), (292, 11)]),
        (30, &[(0, 10), (19, 2), (282, 11)]),
        (31, &[(0, 10), (8, 1), (292, 11)]),
        (152, &[(0, 16), (18, 15), (283, 17)]),
    ];
    for (bar, size, rows) in [(Bar::Vertical, Size { width: 200, height: 120 }, narrow), (Bar::None, Size { width: 300, height: 160 }, wide)] {
        for y in 0..size.height {
            let runs = rows.iter().rev().find(|(from, _)| *from <= y).map_or(&[][..], |row| row.1);
            for x in 0..size.width {
                let expected = runs.iter().rev().find(|(from, _)| *from <= x).map(|run| run.1);
                assert_eq!(child_hit(bar, size, Point { x, y }), expected, "{x},{y}");
            }
        }
    }
}

proptest! {
    /// 点の答えがあるのは、十分に大きいウィンドウの中の点だけ。
    #[test]
    fn a_captioned_child_answers_every_point(width in 0i32..400, height in 0i32..300, x in -5i32..400, y in -5i32..300, barred in any::<bool>()) {
        let bar = if barred { Bar::Vertical } else { Bar::None };
        let size = Size { width, height };
        let inside = width >= 70 && height >= 48 && (0..width).contains(&x) && (0..height).contains(&y);
        prop_assert_eq!(child_hit(bar, size, Point { x, y }).is_some(), inside);
    }
}
