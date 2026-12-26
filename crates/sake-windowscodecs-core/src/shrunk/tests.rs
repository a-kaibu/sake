use proptest::prelude::*;
use sake_image::{Format, Rect, Size, Turn};

use super::{Heights, Turned, band, reached};

/// 上から `top` 行目からの `height` 行の矩形。
fn at(top: u32, height: u32) -> Rect {
    Rect { x: 0, y: top, size: Size { width: 1, height } }
}

proptest! {
    #[test]
    fn a_shrunk_row_covers_the_rows_it_was_made_from(whole in 1_u32..5000, by in 0_u32..4, top in 0_u32..600, height in 1_u32..50, ready in 0_u32..5000) {
        let (by, small) = (1_u32 << by, whole.div_ceil(1_u32 << by));
        let end = top.saturating_add(height);
        prop_assume!(end <= small);
        let heights = Heights { whole, small };
        let rows = band(at(top, height), heights);
        prop_assert!(rows.top <= top.saturating_mul(by) && rows.bottom >= end.saturating_mul(by).min(whole) && rows.bottom <= whole);
        let got = reached(at(top, height), ready, heights);
        prop_assert!(got.iter().zip(top..).all(|(&row, expected)| row == expected && row < small));
        prop_assert_eq!(u32::try_from(reached(at(top, height), rows.bottom, heights).len()), Ok(height));
    }

    #[test]
    fn only_the_read_pixels_are_placed(width in 1_u32..6, height in 1_u32..6, options in 0_u32..32, rows in 0_u32..7) {
        let rows = rows.min(height);
        let turn = Turn::of_options(options);
        let part = Rect { x: 0, y: 0, size: Size { width, height } };
        let turned = Turned { turn, format: Format::Gray8, part, rect: Rect { x: 0, y: 0, size: turn.size(part.size) }, scaler: None };
        let read: Vec<u8> = (1..=u8::MAX).take(usize::try_from(width.saturating_mul(rows)).unwrap_or(0)).collect();
        let lines = turned.lines(&read);
        let kept = vec![0; usize::try_from(turned.rect.size.width).unwrap_or(0)];
        let mut placed: Vec<u8> = lines.iter().flat_map(|line| line.over(&kept)).filter(|&byte| byte != 0).collect();
        placed.sort_unstable();
        let mut expected = read.clone();
        expected.sort_unstable();
        prop_assert_eq!(placed, expected);
        prop_assert_eq!(lines.iter().all(super::Line::full), rows == height);
        prop_assert_eq!(lines.iter().all(super::Line::empty), rows == 0);
    }
}
