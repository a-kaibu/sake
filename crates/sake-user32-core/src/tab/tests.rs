use proptest::prelude::*;

use sake_raster::geom::Size;

use super::{Draw, TabStyles, body, items, owner, paint, row_font};

/// 平均の幅 6 の書体の寸法 (下限 48) の見出し。`height` は tmHeight。
fn items_default(widths: &[i32], height: i32) -> Option<Vec<[i32; 4]>> {
    items(widths, owner::Cell { narrowest: 48, height: height.saturating_add(5) })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn items_touch_and_keep_the_narrowest_width(widths in prop::collection::vec(0i32..200, 1..8), height in 1i32..40, narrowest in 1i32..80) {
        let found = items(&widths, owner::Cell { narrowest, height }).unwrap();
        let mut left = 2;
        for (item, width) in found.iter().zip(&widths) {
            let [l, t, r, b] = *item;
            prop_assert_eq!((l, t, b.saturating_sub(t)), (left, 2, height));
            prop_assert_eq!(r.saturating_sub(l), width.saturating_add(12).max(narrowest));
            left = r;
        }
        prop_assert_eq!(found.len(), widths.len());
    }

    // 画素を一つずつ塗って比べる: 本体より上の画素は、どれかの見出し (選んだものは広げた形) の中だけに塗られ、選んだ見出しの中は全て塗られる。
    #[test]
    fn every_fill_of_a_tab_stays_near_it(widths in prop::collection::vec(0i32..60, 1..5), height in 8i32..16, pick in any::<prop::sample::Index>(), focused in any::<bool>()) {
        let found = items(&widths, owner::Cell { narrowest: 48, height: height.saturating_add(5) }).unwrap();
        let selected = pick.index(found.len());
        let bottom = found[0][3];
        let (width, tall) = (found.last().unwrap()[2].saturating_add(4), bottom.saturating_add(6));
        let at = |x: i32, y: i32| usize::try_from(y.saturating_mul(width).saturating_add(x)).unwrap();
        let draws = paint(Size { width, height: tall }, &found, None, selected, focused).unwrap();
        let mut painted = vec![false; at(0, tall)];
        for draw in &draws {
            if let Draw::Fill([l, t, r, b], _) = *draw {
                prop_assert!(l >= 0 && t >= 0 && r <= width && b <= tall, "{:?}", draw);
                for y in t..b {
                    for x in l..r {
                        painted[at(x, y)] = true;
                    }
                }
            }
        }
        let [l, _, r, _] = found[selected];
        for y in 0..bottom {
            for x in 0..width {
                let grown = x >= l.saturating_sub(2) && x < r.saturating_add(2);
                let listed = found.iter().any(|&[from, top, to, _]| x >= from && x < to && y >= top);
                let hit = painted[at(x, y)];
                if hit {
                    prop_assert!(grown || listed, "({x}, {y})");
                }
                // 選んだ見出しは、上の角の他を全て塗る。
                if grown && y >= 2 {
                    prop_assert!(hit, "({x}, {y})");
                }
            }
        }
        let labels: Vec<usize> = draws.iter().filter_map(|draw| match draw { Draw::Label { index, .. } => Some(*index), Draw::Fill(..) | Draw::Dots(..) | Draw::Within(..) | Draw::Image { .. } => None }).collect();
        prop_assert_eq!(labels.len(), found.len());
        prop_assert_eq!(labels.last(), Some(&selected));
        // 点線はフォーカスがあるときに一つだけ、選んだ見出しの内側。
        let dotted: Vec<[i32; 4]> = draws.iter().filter_map(|draw| match draw { Draw::Dots(rect, _) => Some(*rect), Draw::Fill(..) | Draw::Label { .. } | Draw::Within(..) | Draw::Image { .. } => None }).collect();
        let [left, top, right, bottom] = found[selected];
        let inside = [left.saturating_add(1), top.saturating_add(1), right.saturating_sub(1), bottom.saturating_sub(1)];
        prop_assert_eq!(dotted, if focused { vec![inside] } else { Vec::new() });
    }
}

#[test]
fn a_tab_wider_than_the_control_is_refused() {
    let found = items_default(&[44, 14, 57], 13).unwrap();
    assert_eq!(found, [[2, 2, 58, 20], [58, 2, 106, 20], [106, 2, 175, 20]]);
    assert!(paint(Size { width: 128, height: 40 }, &found, None, 0, false).is_none());
    assert!(paint(Size { width: 192, height: 40 }, &found, None, 3, true).is_none());
}

proptest! {
    #[test]
    fn only_the_measured_tab_styles(style in any::<u32>()) {
        // WS_CHILD を持ち、WS_DISABLED・WS_CLIPSIBLINGS・WS_CLIPCHILDREN・WS_GROUP・WS_TABSTOP・TCS_MULTILINE・TCS_FOCUSONBUTTONDOWN・TCS_FOCUSNEVER の他のビットの無いもの。TCS_OWNERDRAWFIXED を持てば TCS_BUTTONS もよい。
        let other = if style & 0x2000 == 0 { 0xB1FC_6DFF } else { 0xB1FC_4CFF };
        prop_assert_eq!(super::measured(style), style & 0x4000_0000 != 0 && style & other == 0);
    }

    #[test]
    fn a_row_holds_the_headings_up_to_the_width(right in 0i32..1000, width in 0i32..1000) {
        let found = super::one_row(&[[2, 2, right, 20]], width);
        prop_assert_eq!(found, right.saturating_add(2) <= width);
        prop_assert!(super::one_row(&[], width));
    }
}

proptest! {
    #[test]
    fn a_cell_is_the_text_and_the_padding(average in 1i32..40, tall in 1i32..60, icon in prop::option::of(1i32..64), x in 0u16..40, y in 1u16..40) {
        let found = owner::cell(owner::Font { average, tall }, icon, owner::Padding { x, y }).unwrap();
        let text = tall.saturating_sub(1);
        let inner = icon.map_or(text, |height| height.saturating_sub(3).max(text));
        prop_assert_eq!(found.narrowest, average.saturating_mul(6).saturating_add(i32::from(x).saturating_mul(2)));
        prop_assert_eq!(found.height, inner.saturating_add(i32::from(y).saturating_mul(2)));
    }

    #[test]
    fn owner_items_touch_and_keep_the_narrowest_width(labels in prop::collection::vec((0i32..200, any::<bool>()), 1..8), icon in prop::option::of(1i32..64), x in 0u16..40, narrowest in 0i32..120, buttons in any::<bool>(), fixed in any::<bool>()) {
        let strip = if buttons { owner::Strip::Buttons { fixed } } else { owner::Strip::Tabs };
        let (top, bottom, gap) = match strip {
            owner::Strip::Tabs => (2, 21, 0),
            owner::Strip::Buttons { fixed: true } => (0, 19, 3),
            owner::Strip::Buttons { fixed: false } => (0, 22, 3),
        };
        let pad = owner::Padding { x, y: 3 };
        let labels: Vec<owner::Label> = labels.into_iter().map(|(text, image)| owner::Label { text, image }).collect();
        let found = owner::items(&labels, icon, pad, owner::Cell { narrowest, height: 19 }, strip).unwrap();
        let mut left = 2;
        for (item, label) in found.iter().zip(&labels) {
            let [l, t, r, b] = *item;
            let picture = icon.filter(|_| label.image).map_or(0, |width| width.saturating_add(i32::from(x)));
            let width = label.text.saturating_add(i32::from(x).saturating_mul(2)).saturating_add(picture);
            prop_assert_eq!((l, t, b, r.saturating_sub(l)), (left, top, bottom, width.max(narrowest)));
            left = r.saturating_add(gap);
        }
        prop_assert_eq!(found.len(), labels.len());
    }

    #[test]
    fn only_unfixed_buttons_grow(height in any::<i32>(), fixed in any::<bool>()) {
        prop_assert_eq!(owner::Strip::Tabs.row(height), Some(height));
        prop_assert_eq!(owner::Strip::Buttons { fixed }.row(height), if fixed { Some(height) } else { height.checked_add(3) });
    }

    #[test]
    fn only_adding_the_button_style_becomes_buttons(old in any::<u32>(), new in any::<u32>()) {
        prop_assert_eq!(TabStyles { old, new }.becomes_buttons(), old & 0x100 == 0 && new == old | 0x100);
        let adds = TabStyles { old: old & !0x100, new: old | 0x100 }.becomes_buttons();
        prop_assert!(adds);
    }

    #[test]
    fn tabs_at_the_bottom_mirror_the_top(client in -10_000_i32..10_000, width in 0_i32..10_000, height in 0_i32..10_000) {
        prop_assert_eq!(body::Side::of(0x4000_2002), body::Side::Bottom);
        prop_assert_eq!(body::Side::of(0x4000_2000), body::Side::Top);
        let moved = body::lowered(vec![[2, 2, width, 2_i32.saturating_add(height)]], client);
        let floor = client.saturating_sub(2);
        prop_assert_eq!(moved, Some(vec![[2, floor.saturating_sub(height), width, floor]]));
    }

    #[test]
    fn the_two_adjustments_undo_each_other(left in any::<i32>(), top in any::<i32>(), right in any::<i32>(), bottom_edge in any::<i32>(), height in any::<i32>(), bottom in any::<bool>()) {
        let side = if bottom { body::Side::Bottom } else { body::Side::Top };
        let rect = sake_geom::Rect { left, top, right, bottom: bottom_edge };
        let inner = body::adjusted(rect, body::Band { height, side, adjust: body::Adjust::Inner });
        prop_assert_eq!(body::adjusted(inner, body::Band { height, side, adjust: body::Adjust::Outer }), rect);
    }
}

proptest! {
    #[test]
    fn the_selection_follows_its_heading_when_inserting(count in 1u32..20, pick in any::<prop::sample::Index>(), at in any::<prop::sample::Index>()) {
        let selected = u32::try_from(pick.index(sake_num::host_len(count))).map_err(|_| TestCaseError::fail("count"))?;
        let index = u32::try_from(at.index(sake_num::host_len(count.saturating_add(1)))).map_err(|_| TestCaseError::fail("count"))?;
        let mut headings: Vec<u32> = (0..count).collect();
        let chosen = headings.get(sake_num::host_len(selected)).copied();
        headings.insert(sake_num::host_len(index), count);
        let after = super::selection_after_insert(super::Choice { count, selected }, index);
        prop_assert_eq!(headings.get(sake_num::host_len(after)).copied(), chosen);
    }

    #[test]
    fn the_selection_follows_its_heading_when_deleting(count in 1u32..20, pick in any::<prop::sample::Index>(), at in any::<prop::sample::Index>()) {
        let selected = u32::try_from(pick.index(sake_num::host_len(count))).map_err(|_| TestCaseError::fail("count"))?;
        let index = u32::try_from(at.index(sake_num::host_len(count))).map_err(|_| TestCaseError::fail("count"))?;
        let mut headings: Vec<u32> = (0..count).collect();
        let chosen = headings.get(sake_num::host_len(selected)).copied();
        headings.remove(sake_num::host_len(index));
        let after = super::selection_after_delete(super::Choice { count, selected }, index);
        let found = headings.get(sake_num::host_len(after)).copied();
        prop_assert_eq!(found, if selected == index { None } else { chosen });
    }
}

proptest! {
    #[test]
    fn a_row_is_as_tall_as_the_text_or_the_picture(tall in 1i32..100, icon in proptest::option::of(1i32..100)) {
        let row = row_font(tall, icon).unwrap();
        prop_assert!(row >= tall);
        prop_assert!(icon.is_none_or(|height| row.checked_add(2).is_some_and(|sum| sum >= height)));
        prop_assert!(row == tall || Some(row) == icon.and_then(|height| height.checked_sub(2)));
    }
}
