use proptest::prelude::*;
use sake_geom::{Point, Rect, Size};

use super::{AfterInit, Spot, after_init, initial, position};
use crate::cases::User32Case;
use crate::dialog::fake::{DIALOG, Fake, child};
use crate::dialog::state::Mode;
use crate::dialog::window::{DS_ABSALIGN, DS_CENTER};

const TABSTOP: u32 = 0x0001_0000;
const WORK: Rect<i32> = Rect { left: 0, top: 0, right: 1000, bottom: 800 };

fn stopping(count: u32) -> Result<Fake, TestCaseError> {
    let mut fake = Fake::new(count);
    fake.windows.get_mut(child(0)).ok_or_else(|| TestCaseError::fail("子が無い"))?.style |= TABSTOP;
    Ok(fake)
}

fn spot(style: u32, owner: Option<Point<i32>>, outer: Size<i32>) -> Spot {
    Spot { style, owner, units: Point { x: 0, y: 0 }, base: Size { width: 8, height: 16 }, outer, work: WORK }
}

fn failed<T: core::fmt::Debug>(outcome: Result<T, User32Case>) -> Result<T, TestCaseError> {
    outcome.map_err(|case| TestCaseError::fail(format!("{case:?}")))
}

proptest! {
    #[test]
    fn a_centered_box_leaves_even_margins(width in 1i32..999, height in 1i32..799) {
        let at = failed(position(spot(DS_CENTER, None, Size { width, height })))?;
        let left_over = at.x.checked_mul(2).and_then(|twice| WORK.right.saturating_sub(width).checked_sub(twice));
        let top_over = at.y.checked_mul(2).and_then(|twice| WORK.bottom.saturating_sub(height).checked_sub(twice));
        prop_assert!(left_over.is_some_and(|left| left.abs() <= 1) && top_over.is_some_and(|top| top.abs() <= 1));
    }

    #[test]
    fn an_absolute_box_ignores_the_owner(x in 0i32..300, y in 0i32..300) {
        let size = Size { width: 100, height: 100 };
        let absolute = failed(position(spot(DS_ABSALIGN, Some(Point { x, y }), size)))?;
        prop_assert_eq!(absolute, failed(position(spot(0, None, size)))?);
        prop_assert_eq!(failed(position(spot(0, Some(Point { x, y }), size)))?, Point { x, y });
        prop_assert_eq!(position(spot(0, None, Size { width: 1001, height: 1 })), Err(User32Case::DialogLargerThanWorkArea));
    }

    #[test]
    fn the_first_tab_stop_is_passed(param in any::<u64>()) {
        let fake = stopping(2)?;
        let init = failed(initial(&fake, DIALOG, 0, param))?;
        prop_assert_eq!((init.wparam, init.lparam), (child(0).0, param));
        prop_assert_eq!(initial(&Fake::new(2), DIALOG, 0, param), Err(User32Case::DialogWithoutTabStop));
    }

    #[test]
    fn a_child_dialog_passes_no_focus(count in 0u32..4) {
        prop_assert_eq!(failed(initial(&Fake::new(count), DIALOG, crate::restyle::WS_CHILD, 0))?.wparam, 0);
    }

    #[test]
    fn a_modal_box_remembers_the_focus(result in any::<u32>()) {
        let mut fake = stopping(2)?;
        prop_assert_eq!(failed(after_init(&mut fake, DIALOG, result))?, AfterInit::Show);
        prop_assert_eq!(fake.modal.focus, (result != 0).then_some(child(0)));
    }

    #[test]
    fn a_modeless_box_does_not_remember(result in any::<u32>()) {
        let mut fake = stopping(2)?;
        fake.modal.mode = Mode::Modeless;
        prop_assert_eq!(failed(after_init(&mut fake, DIALOG, result))?, AfterInit::Modeless { asked: result != 0 });
        prop_assert_eq!(fake.modal.focus, None);
    }

    #[test]
    fn an_ended_box_only_changes_the_ui_state(value in any::<u32>()) {
        let mut fake = stopping(1)?;
        fake.modal.ended = Some(sake_winapi::step::Halves { low: value, high: 0 });
        prop_assert_eq!(failed(after_init(&mut fake, DIALOG, 1))?, AfterInit::Ended);
    }
}
