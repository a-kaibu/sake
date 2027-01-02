use super::{ChildShow, Framed, FramedCall, FramedShow, PlainShow, child_show, framed_call, framed_show, plain_show};
use crate::cases::User32Case;
use crate::setforeground::Visibility;
use proptest::prelude::*;

/// winuser.h の番号: 子と枠の無いウィンドウを見せる指定。
const SHOWING: [u32; 6] = [1, 4, 5, 8, 9, 10];

fn visibility() -> impl Strategy<Value = Visibility> {
    prop_oneof![Just(Visibility::Visible), Just(Visibility::Hidden)]
}

proptest! {
    #[test]
    fn a_child_follows_the_command_group(seen in visibility(), command in 0_u32..16) {
        let wanted = if SHOWING.contains(&command) {
            Ok(if seen == Visibility::Visible { ChildShow::Already } else { ChildShow::Show })
        } else if command == 0 && seen == Visibility::Visible {
            Ok(ChildShow::Hide)
        } else {
            Err(User32Case::OtherShowForChild)
        };
        prop_assert_eq!(child_show(seen, command), wanted);
    }

    #[test]
    fn a_plain_window_shows_only_by_show_or_normal(seen in visibility(), command in 0_u32..16) {
        let wanted = match (seen == Visibility::Visible, command) {
            (true, 5) => Ok(PlainShow::Already),
            (false, 1 | 5) => Ok(PlainShow::Activate),
            (true, 1) => Err(User32Case::ShowNormalVisible),
            _ => Err(User32Case::OtherShowCommand),
        };
        prop_assert_eq!(plain_show(seen, command), wanted);
    }

    #[test]
    fn a_framed_window_never_restores_when_hidden(menu: bool, size_pending: bool, empty: bool) {
        let shape = framed_show(Framed { menu, size_pending, empty });
        prop_assert_eq!(framed_call(Visibility::Hidden, shape, 9), Err(User32Case::RestoreHiddenFramed));
        prop_assert_eq!(framed_call(Visibility::Visible, shape, 5), Ok(FramedCall::Already));
        prop_assert_eq!(shape == FramedShow::MenuBar, menu && size_pending);
    }
}
