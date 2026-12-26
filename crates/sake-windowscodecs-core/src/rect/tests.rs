//! 矩形の語の受け方・切り詰め方・向きの変え方の性質。画素の番号を広い整数で数えたものと比べる。

use proptest::prelude::{Just, ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, prop_oneof, proptest};
use sake_image::{Rect, Size, Turn};

use super::{Wish, clipped, cut, extent, inside, turned};
use crate::refusal::Refusal;

/// 辺の長さ。小さな値・境の値・整数の端が混ざる。
fn length() -> impl Strategy<Value = u32> {
    prop_oneof![6 => 0..6u32, 1 => Just(0x7FFF_FFFE), 1 => Just(0x7FFF_FFFF), 1 => Just(0x8000_0000), 1 => Just(u32::MAX), 1 => any::<u32>()]
}

/// 矩形の語。
fn word() -> impl Strategy<Value = i32> {
    prop_oneof![6 => -6..8i32, 1 => Just(i32::MIN), 1 => Just(i32::MAX), 1 => Just(i32::MAX - 1), 1 => any::<i32>()]
}

fn size() -> impl Strategy<Value = Size> {
    (length(), length()).prop_map(|(width, height)| Size { width, height })
}

fn words() -> impl Strategy<Value = [i32; 4]> {
    [word(), word(), word(), word()]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// ビットマップの矩形は、空でなく絵の中にあるときだけ受け、負の値は桁あふれにする。切り抜きはどの拒みも E_INVALIDARG。
    #[test]
    fn a_rectangle_stays_inside(words in words(), size in size()) {
        let [x, y, width, height] = words.map(i64::from);
        let expected = if x < 0 || y < 0 || width < 0 || height < 0 {
            Err(Refusal::ValueOverflow)
        } else if width == 0 || height == 0 || x.saturating_add(width) > i64::from(size.width) || y.saturating_add(height) > i64::from(size.height) {
            Err(Refusal::InvalidArgument)
        } else {
            Ok([x, y, width, height])
        };
        let wide = |rect: Rect| [rect.x, rect.y, rect.size.width, rect.size.height].map(i64::from);
        prop_assert_eq!(inside(words, size).map(wide), expected);
        prop_assert_eq!(clipped(words, size).map(wide), expected.map_err(|_| Refusal::InvalidArgument));
    }

    /// 幅と高さは、どちらも負でないときだけ受ける。位置は見ない。
    #[test]
    fn an_extent_ignores_the_position(words in words()) {
        let [_, _, width, height] = words;
        let expected = if width < 0 || height < 0 { Err(Refusal::InvalidArgument) } else { Ok((i64::from(width), i64::from(height))) };
        prop_assert_eq!(extent(words).map(|size| (i64::from(size.width), i64::from(size.height))), expected);
    }

    /// 写す範囲は、求めた範囲と源の両方にある番号の並び。
    #[test]
    fn a_cut_keeps_the_common_positions(start in word(), count in word(), length in length()) {
        let (first, end) = (i64::from(start), i64::from(start).saturating_add(i64::from(count)));
        let (from, to) = (first.max(0), end.min(i64::from(length)));
        let expected = if count <= 0 || from >= to {
            Err(Refusal::InvalidArgument)
        } else if end > i64::from(i32::MAX) {
            Err(Refusal::ValueOverflow)
        } else {
            Ok((from, to.saturating_sub(from)))
        };
        let found = cut(Wish { start: start.cast_unsigned(), count: count.cast_unsigned() }, length);
        prop_assert_eq!(found.map(|(from, size)| (i64::from(from), i64::from(size))), expected);
    }

    /// 向きを変えた絵の画素を一つずつ元の絵へ戻した集まりが、語を戻した矩形の画素の集まりと同じ。
    #[test]
    fn turned_words_cover_the_same_pixels(options in 0..32u32, under in (1..7u32, 1..7u32), at in (0..6u32, 0..6u32), ask in (1..7u32, 1..7u32)) {
        let turn = Turn::of_options(options);
        let under = Size { width: under.0, height: under.1 };
        let shown = turn.size(under);
        let within = |value: u32, below: u32| value.checked_rem(below).unwrap_or(0);
        let (x, y) = (within(at.0, shown.width), within(at.1, shown.height));
        let width = within(ask.0, shown.width.saturating_sub(x)).saturating_add(1);
        let height = within(ask.1, shown.height.saturating_sub(y)).saturating_add(1);
        let words = [x, y, width, height].map(u32::cast_signed);
        let found = inside(turned(words, turn, under), under);
        prop_assert!(found.is_ok(), "{found:?}");
        if let Ok(rect) = found {
            let mut pixels = Vec::new();
            for row in y..y.saturating_add(height) {
                for column in x..x.saturating_add(width) {
                    let one = turn.source(under, Rect { x: column, y: row, size: Size { width: 1, height: 1 } });
                    prop_assert!(one.is_some());
                    pixels.extend(one.map(|one| (one.x, one.y)));
                }
            }
            prop_assert_eq!(pixels.len(), usize::try_from(u64::from(rect.size.width).saturating_mul(u64::from(rect.size.height))).unwrap_or(0));
            prop_assert!(pixels.iter().all(|&(px, py)| px >= rect.x && px < rect.x.saturating_add(rect.size.width) && py >= rect.y && py < rect.y.saturating_add(rect.size.height)));
        }
    }
}
