//! ReleaseDC の性質。

use proptest::prelude::*;
use sake_gdi32_core::display::Display;
use sake_winapi::args::{Hdc, Hwnd};
use sake_winapi::step::{Operation, Step};

use super::{Worked, Facts, Origin, ReleaseDc, ReleaseDcs, Releasing, Work};
use crate::testing::windows_of;
use crate::window::DESKTOP;

const WINDOW: Hwnd = Hwnd(0x1_0010);
const OTHER: Hwnd = Hwnd(0x1_0020);

struct Dcs(Option<(Hwnd, Origin)>, bool);

impl ReleaseDcs for Dcs {
    fn given(&self, _: u32) -> Option<(Hwnd, Origin)> {
        self.0
    }

    fn released(&self, _: u32, _: Hwnd) -> bool {
        self.1
    }
}

fn given() -> impl Strategy<Value = Option<(Hwnd, Origin)>> {
    let aim = prop_oneof![Just(WINDOW), Just(OTHER)];
    let origin = prop_oneof![Just(Origin::Get), Just(Origin::Paint), Just(Origin::Own), Just(Origin::Class(0xC001))];
    proptest::option::of((aim, origin))
}

proptest! {
    #[test]
    fn a_dc_is_released_by_its_origin(given in given(), released in any::<bool>(), desktop in any::<bool>(), screen in any::<bool>()) {
        let windows = windows_of(&[(WINDOW, 1)]);
        let dcs = Dcs(given, released);
        let view = || Releasing { windows: &windows, dcs: &dcs };
        let hwnd = if desktop { Hwnd(DESKTOP) } else { WINDOW };
        let Ok(Step::Ask(Work::Inspect(asked), call)) = ReleaseDc::start(view(), (hwnd, Hdc(7))) else { return Err(TestCaseError::fail("調べる頼みが無い")) };
        prop_assert_eq!(asked, 7);
        let step = ReleaseDc::resume(view(), call, Worked::Facts(Facts { display: None::<Display>, screen }));
        if desktop && screen {
            let discards = matches!(step, Ok(Step::Ask(Work::Discard(7), _)));
            prop_assert!(discards);
        } else if given.is_none() {
            let quiet = matches!(step, Ok(Step::Done(answer)) if answer.value == 0);
            prop_assert_eq!(quiet, desktop || released);
        } else if let Some((aim, origin)) = given {
            let removes = matches!(step, Ok(Step::Ask(Work::Remove { .. }, _)));
            prop_assert_eq!(removes, origin == Origin::Get && aim == hwnd);
            let presents = matches!(step, Ok(Step::Ask(Work::Present { .. }, _)));
            prop_assert_eq!(presents, (origin == Origin::Own && aim == hwnd) || (origin == Origin::Class(0xC001) && !desktop));
        }
    }
}
