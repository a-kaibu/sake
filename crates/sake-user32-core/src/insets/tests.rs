//! 枠と置き場の計算の、任意の値で成り立つ性質の試験。

use proptest::prelude::{ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, proptest};
use sake_geom::{Point, Rect, Size};

use crate::corners::rectangles;

use super::{Insets, Widths, fits, framed, inset, placed, shifted, trimmed, wrapped};

/// 端で止まらない小さな座標。
fn small() -> impl Strategy<Value = i32> {
    -5_000i32..5_000
}

fn rect() -> impl Strategy<Value = Rect<i32>> {
    (small(), small(), small(), small()).prop_map(|(left, top, right, bottom)| Rect { left, top, right, bottom })
}

fn width(rect: Rect<i32>) -> i32 {
    rect.right.saturating_sub(rect.left)
}

fn height(rect: Rect<i32>) -> i32 {
    rect.bottom.saturating_sub(rect.top)
}

/// 題名つきと枠なしの WM_NCCALCSIZE。折り返した後の座標で逆転を調べる。
#[test]
fn exhaustive_client_edges() {
    for rect in rectangles() {
        for (border, upper) in [(0, 0), (8, 31)] {
            let insets = Insets { border, top: upper, edge: 0 };
            let left = crate::corners::shifted(rect.left, i64::from(border));
            let top = crate::corners::shifted(rect.top, i64::from(upper));
            let right = crate::corners::shifted(rect.right, i64::from(border).saturating_neg()).max(left);
            let bottom = crate::corners::shifted(rect.bottom, i64::from(border).saturating_neg()).max(top);
            assert_eq!(insets.client(rect), Rect { left, top, right, bottom });
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 枠を付けたウィンドウのクライアントは、潰れていなければ元の長方形に戻る。
    #[test]
    fn the_client_area_is_the_window_less_the_frame(client in rect(), border in 0i32..20, top in 0i32..60, edge in 0i32..3) {
        let insets = Insets { border, top, edge };
        let back = insets.client(insets.window(client));
        if width(client) >= 0 && height(client) >= 0 {
            prop_assert_eq!(back, client);
        } else {
            prop_assert!(back.right >= back.left && back.bottom >= back.top);
        }
    }

    /// 大きさから作った箱の内は、その大きさのクライアントになる。
    #[test]
    fn a_framed_box_holds_its_client(w in 0i32..2_000, h in 0i32..2_000, border in 0i32..20, top in 0i32..60, x in small(), y in small()) {
        let insets = Insets { border, top, edge: 0 };
        let client = Size { width: w, height: h };
        let window = placed(Point { x, y }, insets.outer(client));
        let inner = insets.inner(window);
        prop_assert_eq!((width(inner), height(inner)), (w, h));
        prop_assert_eq!((inner.left, inner.top), (x.saturating_add(border), y.saturating_add(top)));
    }

    /// 置いた箱の左上と大きさ、削った辺の幅、潰れた内側、収まるかの判定。
    #[test]
    fn boxes_are_placed_and_trimmed(area in rect(), margins in rect(), x in small(), y in small(), w in 0i32..2_000, h in 0i32..2_000, edge in 0i32..50) {
        let corner = shifted(Point { x, y }, Point { x: area.left, y: area.top });
        prop_assert_eq!(corner, Point { x: x.saturating_add(area.left), y: y.saturating_add(area.top) });
        let one = placed(corner, Size { width: w, height: h });
        prop_assert_eq!((one.left, one.top, width(one), height(one)), (corner.x, corner.y, w, h));
        let cut = trimmed(one, margins);
        prop_assert_eq!(width(cut), w.saturating_sub(margins.left).saturating_sub(margins.right));
        prop_assert_eq!(height(cut), h.saturating_sub(margins.top).saturating_sub(margins.bottom));
        let within = inset(one, edge);
        prop_assert_eq!(width(within), w.saturating_sub(edge.saturating_mul(2)).max(0));
        prop_assert_eq!(height(within), h.saturating_sub(edge.saturating_mul(2)).max(0));
        prop_assert_eq!(fits(Size { width: w, height: h }, area), w <= width(area) && h <= height(area));
    }
}

proptest! {
    #[test]
    fn the_frame_width_follows_the_style(style in any::<u32>(), menu in any::<bool>()) {
        let widths = Widths { border: 1, dialog: 3, captioned: 8, sizing: 9, caption: 23, menu: 20 };
        let got = framed(style, menu, widths);
        let thick = style & 0x0004_0000 != 0;
        let (border, caption) = match style & 0x00C0_0000 {
            0 => (if thick { 8 } else { 0 }, 0),
            0x0080_0000 => (if thick { 9 } else { 1 }, 0),
            0x0040_0000 => (if thick { 9 } else { 3 }, 0),
            _ => (if thick { 9 } else { 8 }, 23),
        };
        prop_assert_eq!(got, Insets { border, top: border.saturating_add(caption).saturating_add(if menu { 20 } else { 0 }), edge: 0 });
    }
}

proptest! {
    #[test]
    fn wrapped_boxes_wrap(left in any::<i32>(), top in any::<i32>(), width in any::<i32>(), height in any::<i32>()) {
        let got = wrapped(Point { x: left, y: top }, Size { width, height });
        prop_assert_eq!((got.left, got.top), (left, top));
        prop_assert_eq!((got.right.wrapping_sub(left), got.bottom.wrapping_sub(top)), (width, height));
    }
}

proptest! {
    #[test]
    fn a_menu_bar_only_grows_the_top(border in 0i32..20, top in 0i32..60, edge in 0i32..3, height in 0i32..100) {
        let insets = Insets { border, top, edge };
        prop_assert_eq!(insets.with_bar(height), Insets { border, top: top.saturating_add(height), edge });
    }
}
