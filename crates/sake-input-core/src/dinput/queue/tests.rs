use proptest::prelude::*;

use super::{Arrival, Buffer, Feed, Item, Shape, Source, Stamp};
use crate::dinput::custom::{Assignment, Kind};
use crate::dinput::layout::{Axis, Layout, Moves, Place};

const fn item(number: u32) -> Item {
    Item { offset: number, data: number, stamp: Stamp { sequence: number, time: number } }
}

fn feed(layout: Layout, size: u32, absolute: bool) -> Feed {
    Feed::new(Shape::new(layout, None), Buffer::new(size), absolute, [0; 3])
}

fn data(feed: &mut Feed) -> Vec<(u32, u32)> {
    feed.buffer_mut().read(u32::MAX, false).items.iter().map(|item| (item.offset, item.data)).collect()
}

proptest! {
    /// 持つのは新しい方から大きさより一つ少ない数で、何か捨てたら知らせる。
    #[test]
    fn the_buffer_keeps_the_newest(size in 0_u32..12, count in 0_u32..24) {
        let mut buffer = Buffer::new(size);
        (0..count).for_each(|number| buffer.push(item(number)));
        let read = buffer.read(u32::MAX, false);
        let kept = count.min(size.saturating_sub(1));
        prop_assert_eq!(read.items, (count.saturating_sub(kept)..count).map(item).collect::<Vec<_>>());
        prop_assert_eq!(read.overflowed, size != 0 && count > kept);
    }

    /// 捨てた知らせは次の読み取りだけで、覗くだけでは出来事は残る。
    #[test]
    fn reading_clears_the_overflow_once(size in 1_u32..12, count in 0_u32..24, want in 0_u32..24, peek: bool) {
        let mut buffer = Buffer::new(size);
        (0..count).for_each(|number| buffer.push(item(number)));
        let first = buffer.read(want, peek);
        let second = buffer.read(u32::MAX, false);
        prop_assert!(!second.overflowed);
        let total = count.min(size.saturating_sub(1));
        let taken = u32::try_from(first.items.len()).unwrap();
        prop_assert_eq!(taken, want.min(total));
        prop_assert_eq!(u32::try_from(second.items.len()).unwrap(), if peek { total } else { total.saturating_sub(taken) });
    }

    /// キーは、知らせた状態が変わるときだけ出来事になる。
    #[test]
    fn keys_report_only_changes(steps in proptest::collection::vec((any::<u8>(), any::<bool>()), 0..64)) {
        let mut feed = feed(Layout::Keyboard, 1024, false);
        let mut shown = std::collections::BTreeSet::new();
        let mut expected = Vec::new();
        for (key, down) in steps {
            let arrival = feed.key(key, down, Stamp::default());
            let changed = if down { shown.insert(key) } else { shown.remove(&key) };
            prop_assert_eq!(arrival == Arrival::Changed, changed);
            if changed {
                expected.push((u32::from(key), if down { 0x80 } else { 0 }));
            }
        }
        prop_assert_eq!(data(&mut feed), expected);
    }

    /// 絶対の位置は、二つ目からの差で、合計は最後の位置と最初の位置の差。
    #[test]
    fn absolute_positions_give_differences(places in proptest::collection::vec((0_i32..0x1_0000, 0_i32..0x1_0000), 1..16)) {
        let mut feed = feed(Layout::Mouse, 1024, false);
        for &(x, y) in &places {
            feed.place([x, y], Stamp::default());
        }
        let (first, last) = (places[0], places.last().copied().unwrap());
        prop_assert_eq!(feed.placed(), [last.0.wrapping_sub(first.0), last.1.wrapping_sub(first.1)]);
        let mut sum = [0_i32; 2];
        for (offset, value) in data(&mut feed) {
            let axis = usize::from(offset == 4);
            sum[axis] = sum[axis].wrapping_add(value.cast_signed());
        }
        prop_assert_eq!(sum, feed.placed());
    }

    /// 絶対の軸を求めるのは、相対 (2) と書いていない自作の形式だけ。
    #[test]
    fn only_custom_formats_ask_for_positions(flags in 0_u32..4, size in 0_u32..9, given: bool) {
        let custom = Assignment::new(Kind::Mouse, crate::dinput::custom::Header { flags, size }).map(Assignment::finish).filter(|_| given);
        let shape = Shape::new(Layout::Mouse, custom);
        prop_assert_eq!(shape.is_absolute(), given && flags < 2 && size.is_multiple_of(4));
    }

    /// 一度の動きの出来事は同じ通し番号で、絶対の軸は合計を知らせる。
    #[test]
    fn a_move_shares_one_stamp(moves in proptest::collection::vec(any::<[i32; 3]>(), 0..8), absolute: bool) {
        let mut feed = feed(Layout::Mouse, 1024, absolute);
        let mut total = [0_i32; 3];
        for (number, by) in (0_u32..).zip(&moves) {
            feed.moved(*by, Stamp { sequence: number, time: 0 });
            let items = feed.buffer_mut().read(u32::MAX, false).items;
            let mut expected = Vec::new();
            for axis in 0..3 {
                total[axis] = total[axis].wrapping_add(by[axis]);
                prop_assert_eq!([Axis::X, Axis::Y, Axis::Wheel][axis].of(Moves { x: by[0], y: by[1], wheel: by[2] }), by[axis]);
                if by[axis] != 0 {
                    let value = if absolute { total[axis] } else { by[axis] };
                    expected.push(Item { offset: [0, 4, 8][axis], data: value.cast_unsigned(), stamp: Stamp { sequence: number, time: 0 } });
                }
            }
            prop_assert_eq!(items, expected);
        }
    }
}

#[test]
fn offsets_follow_the_format() {
    let keyboard = Shape::new(Layout::Keyboard, None);
    let mouse = Shape::new(Layout::Mouse, None);
    let late = Shape::new(Layout::Axis(Axis::Y, Place::Late), None);
    assert_eq!(keyboard.offset(Source::Key(0x1E)), Some(0x1E));
    assert_eq!(keyboard.offset(Source::Button(0)), None);
    assert_eq!([Axis::X, Axis::Y, Axis::Wheel].map(|axis| mouse.offset(Source::Axis(axis))), [Some(0), Some(4), Some(8)]);
    assert_eq!([0, 2].map(|button| mouse.offset(Source::Button(button))), [Some(12), Some(14)]);
    assert_eq!(late.offset(Source::Axis(Axis::Y)), Some(4));
    assert_eq!(late.offset(Source::Axis(Axis::X)), None);
}
