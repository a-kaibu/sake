use super::{DIGEST_START, Inset, digest, overlay_client, pixels, row_ranges, screen_from};
use proptest::prelude::*;
use sake_geom::{Point, Rect, Size};

fn rect() -> impl Strategy<Value = Rect<i32>> {
    (-6i32..6, -6i32..6, 0i32..8, 0i32..8).prop_map(|(left, top, width, height)| Rect { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) })
}

/// 長方形の中の画素を上の行から並べた (x, y)。
fn cells(rect: Rect<i32>) -> Vec<(i32, i32)> {
    (rect.top..rect.bottom).flat_map(|y| (rect.left..rect.right).map(move |x| (x, y))).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn an_inset_numbers_the_cells_of_the_inner_rectangle(window in rect(), client in rect(), at in 0usize..80) {
        let inset = Inset::client(window, client);
        let outer = cells(window);
        prop_assume!(!outer.is_empty());
        let at = at.checked_rem(outer.len()).unwrap();
        let expected = cells(client).iter().position(|cell| *cell == outer[at]);
        prop_assert_eq!(inset.index(at), expected);
        prop_assert_eq!(pixels(inset.size), cells(client).len());
    }

    #[test]
    fn overlaying_copies_the_part_on_the_screen(width in 0u32..8, height in 0u32..8, client in rect()) {
        let size = Size { width, height };
        let canvas: Vec<u8> = (0..pixels(Size { width: client.size().width, height: client.size().height }).saturating_mul(4)).map(|at| at.to_le_bytes()[0] | 1).collect();
        let mut screen = vec![0; pixels(size).saturating_mul(4)];
        overlay_client(&mut screen, size, client, &canvas);
        let inner = cells(client);
        let whole = Rect { left: 0, top: 0, right: i32::try_from(width).unwrap(), bottom: i32::try_from(height).unwrap() };
        for (at, cell) in cells(whole).into_iter().enumerate() {
            let expected = inner.iter().position(|&other| other == cell).map_or([0; 4], |from| canvas.as_chunks::<4>().0[from]);
            prop_assert_eq!(screen.as_chunks::<4>().0[at], expected);
        }
    }

    #[test]
    fn row_ranges_cover_the_cells_of_the_area(width in 0u32..8, area in rect()) {
        let inside = area.left >= 0 && area.top >= 0 && area.bottom >= 0 && i64::from(area.right) <= i64::from(width);
        let ranges = row_ranges(width, area);
        prop_assert_eq!(ranges.is_some(), inside);
        if let Some(ranges) = ranges {
            let bytes: Vec<usize> = ranges.into_iter().flatten().collect();
            let across = usize::try_from(width).unwrap();
            let expected: Vec<usize> = cells(area).into_iter().flat_map(|(x, y)| {
                let start = usize::try_from(y).unwrap().saturating_mul(across).saturating_add(usize::try_from(x).unwrap()).saturating_mul(4);
                start..start.saturating_add(4)
            }).collect();
            prop_assert_eq!(bytes, expected);
        }
    }

    #[test]
    fn a_digest_follows_the_bytes(first in proptest::collection::vec(any::<u8>(), 0..8), second in proptest::collection::vec(any::<u8>(), 0..8)) {
        let joined: Vec<u8> = first.iter().chain(&second).copied().collect();
        prop_assert_eq!(digest(digest(DIGEST_START, &first), &second), digest(DIGEST_START, &joined));
    }

    #[test]
    fn the_screen_seen_from_a_window_is_shifted_back(x in any::<i32>(), y in any::<i32>(), width in 0i32..2000, height in 0i32..2000) {
        let area = screen_from(Point { x, y }, Size { width, height });
        prop_assert_eq!((area.left, area.top), (i64::from(x).saturating_neg(), i64::from(y).saturating_neg()));
        prop_assert_eq!((area.right.saturating_sub(area.left), area.bottom.saturating_sub(area.top)), (i64::from(width), i64::from(height)));
    }
}
