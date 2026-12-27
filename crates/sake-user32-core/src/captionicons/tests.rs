use core::num::NonZeroU32;

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::Hwnd;

use super::{CaptionIcons, Icons, Kind, Making};

#[derive(Clone, Copy, Debug)]
enum Call {
    Set(bool, u32),
    Asked(bool),
    Forget,
}

fn call() -> impl Strategy<Value = Call> {
    prop_oneof![(any::<bool>(), 0..4u32).prop_map(|(big, icon)| Call::Set(big, icon)), any::<bool>().prop_map(Call::Asked), Just(Call::Forget)]
}

/// 置いた大きいアイコン、置いた小さいアイコン、尋ねた印。
#[derive(Clone, Copy, Default)]
struct Model {
    big: u32,
    small: u32,
    asked: bool,
}

proptest! {
    #[test]
    fn each_window_keeps_its_own_icons(calls in proptest::collection::vec((0..3u32, call()), 0..24)) {
        let mut table = CaptionIcons::default();
        let mut model: BTreeMap<u32, Model> = BTreeMap::new();
        let mut handles = 100u32;
        for (number, call) in calls {
            let window = Hwnd(number);
            match call {
                Call::Set(big, icon) => {
                    let (after, making) = table.of(window).set(big, NonZeroU32::new(icon));
                    let after = match making {
                        Making::Keep => after,
                        Making::From(_) => {
                            handles = handles.saturating_add(1);
                            after.made(NonZeroU32::MIN.saturating_add(handles))
                        }
                    };
                    table.keep(window, after);
                    let mut entry = model.get(&number).copied().unwrap_or_default();
                    if big { entry.big = icon; } else { entry.small = icon; }
                    entry.asked = false;
                    model.insert(number, entry);
                }
                Call::Asked(asked) => {
                    table.mark_asked(window, asked);
                    let entry = model.get(&number).copied().unwrap_or_default();
                    model.insert(number, Model { asked, ..entry });
                }
                Call::Forget => {
                    table.forget(window);
                    model.remove(&number);
                }
            }
            for other in 0..3 {
                let icons: Icons = table.of(Hwnd(other));
                let expected = model.get(&other).copied().unwrap_or_default();
                prop_assert_eq!(icons.get(Kind::Big), expected.big);
                prop_assert_eq!(icons.get(Kind::Small), expected.small);
                prop_assert_eq!(icons.asked(), expected.asked);
                let made = icons.get(Kind::SmallOrMade);
                if expected.small == 0 && made != 0 {
                    prop_assert!(table.is_made(made) && expected.big != 0);
                } else {
                    prop_assert_eq!(made, expected.small);
                }
            }
            prop_assert!(!table.is_made(0));
        }
    }
}
