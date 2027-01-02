use super::{Act, Control, Extended, Received, Repaints, SetText, act, list_message, set_text, themed_progress};
use crate::cases::User32Case;
use crate::control::kind::Kind;
use crate::look::Mark;
use crate::selection::Selection;
use crate::defwindow::Capture;
use crate::setforeground::Visibility;
use crate::template::Styles;
use proptest::prelude::*;

fn kinds() -> impl Strategy<Value = Kind> {
    prop_oneof![
        Just(Kind::TextStatic),
        Just(Kind::MessageText),
        Just(Kind::GroupBox),
        Just(Kind::OwnerButton),
        Just(Kind::FrameStatic),
        any::<bool>().prop_map(|default| Kind::PushButton { default }),
        any::<bool>().prop_map(|automatic| Kind::CheckBox { automatic, checked: false, mark: Mark::Tick }),
        (any::<bool>(), any::<bool>()).prop_map(|(multiline, in_combo)| Kind::Edit { multiline, in_combo, selection: Selection::default() }),
        Just(Kind::IconStatic { icon: 0 }),
        Just(Kind::ImageStatic { image: 0 }),
        Just(Kind::Progress { low: 0, high: 100, pos: 0 }),
    ]
}

fn pair() -> impl Strategy<Value = (Visibility, Capture)> {
    (any::<bool>(), any::<bool>()).prop_map(|(shown, held)| (if shown { Visibility::Visible } else { Visibility::Hidden }, if held { Capture::Held } else { Capture::Free }))
}

const fn of(kind: &Kind, shown: Visibility, capture: Capture) -> Control<'_> {
    Control { kind, styles: Styles { style: 0, ex_style: 0 }, shown, capture, extended: Extended::Outside }
}

proptest! {
    #[test]
    fn the_text_and_font_messages_belong_to_every_control(kind in kinds(), (shown, capture) in pair(), lparam: u32) {
        let control = of(&kind, shown, capture);
        for (message, wanted) in [(0x000C, Act::SetText), (0x000D, Act::GetText), (0x000E, Act::TextLength), (0x0030, Act::SetFont), (0x0031, Act::GetFont), (0x000F, Act::Paint), (0x000A, Act::Enable)] {
            prop_assert_eq!(act(control, Received { message, lparam }), Ok(wanted));
        }
        let cancel = act(control, Received { message: 0x001F, lparam });
        prop_assert_eq!(cancel, if capture == Capture::Held { Err(User32Case::CancelModeWithCapture) } else { Ok(Act::Nothing) });
    }

    #[test]
    fn button_numbers_are_only_for_things_that_press(kind in kinds(), (shown, capture) in pair(), message in 0x00F2_u32..0x00F6) {
        let answer = act(of(&kind, shown, capture), Received { message, lparam: 0 });
        let pressing = matches!(kind, Kind::PushButton { .. } | Kind::CheckBox { .. } | Kind::OwnerButton);
        prop_assert_eq!(answer == Ok(Act::Button), pressing);
    }

    #[test]
    fn unknown_numbers_are_refused(kind in kinds(), (shown, capture) in pair(), message in 0x8000_u32.., lparam: u32) {
        prop_assert_eq!(act(of(&kind, shown, capture), Received { message, lparam }), Err(User32Case::UnmeasuredControlMessage));
    }

    #[test]
    fn list_and_bar_numbers_are_the_documented_ones(message in 0_u32..0x500) {
        prop_assert_eq!(list_message(message), [0x143, 0x146, 0x147, 0x148, 0x149, 0x14E].contains(&message));
        prop_assert_eq!(themed_progress(message), [0x113, 0x401, 0x402, 0x406, 0x407, 0x408, 0x410, 0x411].contains(&message));
    }

    #[test]
    fn set_text_refuses_what_was_not_measured(kind in kinds(), (shown, capture) in pair()) {
        let answer = set_text(of(&kind, shown, capture));
        let combo_edit = matches!(kind, Kind::Edit { in_combo: true, .. });
        let measured = combo_edit || matches!(kind, Kind::PushButton { .. } | Kind::OwnerButton | Kind::TextStatic);
        let plain = matches!(kind, Kind::Edit { multiline: false, in_combo: false, .. });
        let wanted = if matches!(kind, Kind::IconStatic { .. }) {
            Err(User32Case::UnmeasuredStaticImage)
        } else if matches!(kind, Kind::Edit { multiline: true, .. }) {
            Err(User32Case::EditSetText)
        } else if shown == Visibility::Visible && !measured && !plain {
            Err(User32Case::VisibleControlRepaint)
        } else if let Kind::Edit { in_combo, .. } = kind {
            Ok(SetText::Edit { in_combo })
        } else {
            let presses = matches!(kind, Kind::PushButton { .. } | Kind::OwnerButton | Kind::CheckBox { .. });
            Ok(SetText::Store { repaints: if presses { Repaints::Twice } else { Repaints::Once } })
        };
        prop_assert_eq!(answer, wanted);
    }
}
