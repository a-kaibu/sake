use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::Hwnd;

use super::{Memory, Range, Ranges, Scrolls, Trail};

#[derive(Clone, Copy, Debug)]
enum Call {
    Hold(Range, Range),
    Forget,
}

fn range() -> impl Strategy<Value = Range> {
    (-2..3i32, -2..300i32, 0..5u32, -1..2i32).prop_map(|(min, max, page, pos)| Range { min, max, page, pos })
}

fn call() -> impl Strategy<Value = Call> {
    prop_oneof![(range(), range()).prop_map(|(across, down)| Call::Hold(across, down)), Just(Call::Forget)]
}

fn extent(range: Range) -> Option<(u32, u32)> {
    (range.min == 0 && range.pos == 0 && range.max >= 0).then(|| (range.max.unsigned_abs(), range.page))
}

proptest! {
    #[test]
    fn each_window_keeps_its_own_ranges(calls in proptest::collection::vec((0..4u32, call()), 0..24)) {
        let mut scrolls = Scrolls::default();
        let mut model = BTreeMap::new();
        for (number, call) in calls {
            match call {
                Call::Hold(across, down) => {
                    scrolls.hold(Hwnd(number), Ranges { horizontal: across, vertical: down });
                    model.insert(number, (across, down));
                }
                Call::Forget => {
                    scrolls.forget(Hwnd(number));
                    model.remove(&number);
                }
            }
            for other in 0..4 {
                let held = model.get(&other).copied();
                let found = scrolls.of(Hwnd(other));
                let memory = held.map_or(Memory::Absent, |(horizontal, vertical)| Memory::Held(Ranges { horizontal, vertical }));
                prop_assert!(found.memory == memory);
                prop_assert_eq!(found.trail == Trail::Disabled, held.is_some());
                let across = scrolls.across(Hwnd(other)).map(|extent| (extent.max, extent.page));
                let down = scrolls.down(Hwnd(other)).map(|extent| (extent.max, extent.page));
                prop_assert_eq!(across, held.and_then(|(horizontal, _)| extent(horizontal)));
                prop_assert_eq!(down, held.and_then(|(_, vertical)| extent(vertical)));
            }
        }
    }

    /// 子ウィンドウの作成は、様式にスクロールバーがあるときだけ、両方のバーに既定の範囲を置く。
    #[test]
    fn a_born_child_has_ranges_only_with_bars(style in any::<u32>()) {
        let mut scrolls = Scrolls::default();
        scrolls.born_child(Hwnd(1), style);
        let expected = if style & 0x0030_0000 == 0 { Memory::Absent } else { Memory::Held(Ranges::DEFAULT) };
        prop_assert!(scrolls.of(Hwnd(1)).memory == expected);
        prop_assert!(scrolls.of(Hwnd(1)).trail == Trail::Clears);
    }

    /// 捨てた覚えは何も置いていないものになり、他のウィンドウの覚えは残る。
    #[test]
    fn discarding_forgets_only_that_window(style in any::<u32>()) {
        let mut scrolls = Scrolls::default();
        scrolls.born_child(Hwnd(1), style);
        scrolls.born_child(Hwnd(2), style);
        let other = scrolls.of(Hwnd(2)).memory;
        scrolls.discard(Hwnd(1));
        prop_assert!(scrolls.of(Hwnd(1)).memory == Memory::Absent);
        prop_assert!(scrolls.of(Hwnd(2)).memory == other);
    }
}
