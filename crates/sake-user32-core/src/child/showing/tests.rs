use proptest::prelude::*;
use sake_winapi::args::Hwnd;

use super::*;

/// 測った順の決定表を、ビットを一つずつ見て書いた答え。
fn decided(child: Shown) -> Result<Showing, Unmeasured> {
    let bit = |word: u32, at: u32| (word >> at) & 1 == 1;
    let clips = bit(child.parent_style, 25);
    let nested = matches!(child.parent_family, Family::Child { .. });
    if bit(child.ex_style, 5) {
        Err(Unmeasured::Transparent)
    } else if !clips {
        Ok(Showing::Revealed(Drawing::Later))
    } else if !nested {
        Ok(Showing::Revealed(Drawing::Now))
    } else if bit(child.style, 25) && bit(child.style, 26) && child.below == Below::Bare {
        Ok(Showing::Inline)
    } else {
        Err(Unmeasured::Nested)
    }
}

fn family() -> impl Strategy<Value = Family> {
    prop_oneof![Just(Family::Top), Just(Family::Owned { owner: Hwnd(1) }), Just(Family::Child { parent: Hwnd(1), id: 0 })]
}

proptest! {
    #[test]
    fn showing_matches_a_decision_list(style in any::<u32>(), ex_style in any::<u32>(), filled in any::<bool>(), parent_style in any::<u32>(), parent_family in family()) {
        let below = if filled { Below::Filled } else { Below::Bare };
        let child = Shown { style, ex_style, below, parent_style, parent_family };
        prop_assert_eq!(showing(child), decided(child));
    }
}
