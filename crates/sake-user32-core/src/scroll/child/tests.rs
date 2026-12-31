use proptest::prelude::*;

use super::merged;
use crate::scroll::{How, LastError, Memory, Range, Ranges, Scroll, Side};

fn range() -> impl Strategy<Value = Range> {
    (-3..3i32, -3..300i32, 0..6u32, -3..300i32).prop_map(|(min, max, page, pos)| Range { min, max, page, pos })
}

proptest! {
    /// mask の指さない欄は今のまま、指す欄は渡した値。
    #[test]
    fn only_the_named_fields_change(current in range(), given in range(), mask in 0u32..8) {
        let found = merged(current, mask, given);
        let from = |bit: u32| if mask & bit != 0 { given } else { current };
        prop_assert_eq!((found.min, found.max), (from(1).min, from(1).max));
        prop_assert_eq!(found.page, from(2).page);
        prop_assert_eq!(found.pos, from(4).pos);
    }

    /// 子は、両方のバーの最小と最大が等しくなったときだけ覚えを捨て、描き直しは来ない。
    #[test]
    fn a_child_discards_only_two_flat_ranges(across in range(), given in range()) {
        let mut scrolls = crate::scroll::Scrolls::default();
        scrolls.born_child(sake_winapi::args::Hwnd(1), 0x0030_0000);
        let held = Scroll { memory: Memory::Held(Ranges::DEFAULT.with(Side::Horizontal, across)), ..scrolls.of(sake_winapi::args::Hwnd(1)) };
        let Ok(settled) = held.settle(How::Child, Side::Vertical, given, 0x0030_0000) else { return Err(TestCaseError::fail("断った")) };
        let flat = across.min == across.max && given.min == given.max;
        prop_assert_eq!(settled.error == Some(LastError::NoScrollBars), flat);
        prop_assert_eq!(matches!(settled.scroll.memory, Memory::Held(_)), !flat);
        prop_assert_eq!(settled.draws, 0);
    }
}
