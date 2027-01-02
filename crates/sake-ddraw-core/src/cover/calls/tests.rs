use sake_raster::geom::Size;
use proptest::prelude::*;
use sake_winapi::args::{ComObject, Flags, Hwnd, Number};
use sake_winapi::step::{Operation as _, Step};

use super::handlers::{RestoreDisplayMode, SetCooperativeLevel, SetDisplayMode, SetDisplayModeFirst};
use super::{Covering, Initial, Looked, Screenwise, Told};
use crate::borrow::bench::{THIS, memory, run, table};
use crate::faces::{DrawVersion, Maker};
use crate::held::Device;
use crate::objects::Kind;

const SCREEN: Size<u32> = Size { width: 1024, height: 768 };

proptest! {
    #[test]
    fn ddraw_a_switch_asks_each_move_once(exclusive in any::<bool>(), bpp in prop::sample::select(vec![8u32, 16, 32])) {
        let mut table = table(Kind::Device(Box::new(Device::new(DrawVersion::Seventh, Maker::Ex))));
        let memory = &mut memory();
        let flags = Flags(if exclusive { 0x11 } else { 8 });
        let asked = run(&mut table, memory, |state| SetCooperativeLevel::start(state, (THIS, Hwnd(7), flags))).unwrap();
        let Step::Ask(Screenwise::Look { .. }, kept) = asked else { return Err(TestCaseError::fail("問いが無い")) };
        let looked = Told::Looked(Looked { screen: SCREEN, window: true, fits: true });
        let step = run(&mut table, memory, |state| SetCooperativeLevel::resume(state, kept, looked)).unwrap();
        prop_assert_eq!(matches!(step, Step::Ask(Screenwise::Shift(_), _)), exclusive);
        let set = run(&mut table, memory, |state| SetDisplayMode::start(state, (THIS, Number(640), Number(480), Number(bpp), Number(0), Flags(0)))).unwrap();
        let Step::Ask(Screenwise::Look { .. }, kept) = set else { return Err(TestCaseError::fail("問いが無い")) };
        let step = run(&mut table, memory, |state| SetDisplayMode::resume(state, kept, looked)).unwrap();
        prop_assert!(matches!(step, Step::Ask(Screenwise::Shift(_), _)));
        let first = run(&mut table, memory, |state| SetDisplayModeFirst::start(state, (THIS, Number(1), Number(1), Number(bpp)))).unwrap();
        prop_assert!(matches!(first, Step::Done(_)));
        let restore = run(&mut table, memory, |state| RestoreDisplayMode::start(state, (THIS,))).unwrap();
        let looks = matches!(restore, Step::Ask(Screenwise::Look { .. }, _));
        prop_assert!(looks);
        prop_assert!(run(&mut table, memory, |state| RestoreDisplayMode::start(state, (ComObject(1),))).is_err());
    }

    #[test]
    fn ddraw_a_finished_switch_clears_the_error_once_it_moved(moved in any::<bool>(), result in any::<u32>()) {
        let mut covering = Covering::new(None, Vec::new(), result, Initial::Keep);
        covering.moved = moved;
        let Step::Done(answer) = covering.advance(|covering| covering) else { return Err(TestCaseError::fail("終わらない")) };
        prop_assert_eq!(answer.value, result);
        prop_assert_eq!(answer.error.is_some(), moved);
    }

    #[test]
    fn ddraw_a_shifted_switch_remembers_that_it_moved(moved in any::<bool>()) {
        let covering = Covering::new(None, Vec::new(), 0, Initial::Keep);
        let Ok(Step::Done(answer)) = covering.clone().resumed(Told::Shifted(moved), |covering| covering) else { return Err(TestCaseError::fail("終わらない")) };
        prop_assert_eq!(answer.error.is_some(), moved);
        let looked = Told::Looked(Looked { screen: SCREEN, window: moved, fits: moved });
        prop_assert!(covering.resumed(looked, |covering| covering).is_err());
    }
}
