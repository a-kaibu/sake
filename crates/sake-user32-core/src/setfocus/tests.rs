use proptest::prelude::*;

use super::*;
use crate::testing::{Styled, thread_of, windows_styled};
use crate::window::Family;

const TOP: Hwnd = Hwnd(0x10);
const MIDDLE: Hwnd = Hwnd(0x20);
const LEAF: Hwnd = Hwnd(0x30);
const CHAIN: [Hwnd; 3] = [TOP, MIDDLE, LEAF];

/// 親子三段の表。`disabled` の段は WS_DISABLED。
fn chain(disabled: [bool; 3]) -> Windows {
    let opened = CHAIN.iter().zip(disabled).enumerate().map(|(level, (&hwnd, off))| {
        let family = level.checked_sub(1).and_then(|above| CHAIN.get(above)).map_or(Family::Top, |&parent| Family::Child { parent, id: 0 });
        let style = if off { WS_DISABLED } else { 0 };
        (hwnd, Styled { thread: 1, family, children: Vec::new(), style, ex_style: 0, visible: true })
    });
    windows_styled(opened)
}

fn hwnds() -> impl Strategy<Value = Option<Hwnd>> {
    prop::sample::select(vec![None, Some(TOP), Some(MIDDLE), Some(LEAF), Some(Hwnd(0x99))])
}

proptest! {
    #[test]
    fn the_top_and_the_disabled_follow_the_parents(disabled: [bool; 3], level in 0usize..3) {
        let (top, reach) = ascend(&chain(disabled), CHAIN[level]);
        let any = disabled.iter().take(level.saturating_add(1)).any(|&off| off);
        prop_assert_eq!(top, TOP);
        prop_assert_eq!(reach == Reach::Disabled, any);
    }

    #[test]
    fn the_way_follows_the_focus_and_the_active_window(disabled: [bool; 3], focus in hwnds(), active in hwnds()) {
        let windows = chain(disabled);
        let iconics = Iconics::default();
        let view = || Focusing { windows: &windows, iconics: &iconics, thread: thread_of(1), focus, active };
        let first = SetFocus::start(view(), (LEAF,)).unwrap();
        prop_assert_eq!(first, Step::Ask(Move::Queue, Next::Aiming(LEAF)));
        let step = SetFocus::resume(view(), Next::Aiming(LEAF), ()).unwrap();
        let expected = if focus == Some(LEAF) {
            Step::Done(Answer::new(LEAF.0))
        } else if disabled.iter().any(|&off| off) {
            Step::Done(Answer::fail(WinError::INVALID_PARAMETER, 0))
        } else if active == Some(TOP) {
            Step::Ask(Move::Within { hwnd: LEAF }, Next::Leaving)
        } else {
            Step::Ask(Move::Activate { top: TOP, hwnd: LEAF }, Next::Leaving)
        };
        prop_assert_eq!(step, expected);
        let other = SetFocus::start(Focusing { thread: thread_of(2), ..view() }, (LEAF,)).is_err();
        prop_assert!(other);
    }
}
