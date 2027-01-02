use super::{HiddenPlace, Popup, Presence, Quiet, Relocation, Rewrite, ShownMove, hidden_shape, quiet_show_case, relocation, shown_move_case};
use proptest::prelude::*;

fn presences() -> impl Strategy<Value = Presence> {
    prop_oneof![Just(Presence::Hidden), Just(Presence::Inactive), Just(Presence::Active)]
}

/// 題名の欄のあるポップアップが混ざる様式。
fn styles() -> impl Strategy<Value = u32> {
    prop_oneof![any::<u32>(), Just(0x84CA_0000_u32), Just(0x94C8_0000_u32)]
}

proptest! {
    #[test]
    fn only_two_flag_words_place_a_hidden_window(flags: u32) {
        let wanted = [(0, HiddenPlace::Activated), (0x41, HiddenPlace::Shown)].into_iter().find(|(word, _)| *word == flags).map(|(_, shape)| shape);
        prop_assert_eq!(hidden_shape(flags), wanted);
    }

    #[test]
    fn a_popup_moves_only_when_active_and_measured(presence in presences(), style in styles(), menu: bool, client_empty: bool, unchanged: bool) {
        let popup = style & 0x00C0_0000 == 0x00C0_0000 && style & 0xC000_0000 == 0x8000_0000 && !menu;
        let got = shown_move_case(Popup { presence, style, menu, client_empty, unchanged });
        prop_assert_eq!(got.is_ok(), presence == Presence::Active && popup && client_empty != unchanged);
        if let Ok(shape) = got {
            prop_assert_eq!(shape == ShownMove::Same, unchanged);
        }
    }

    #[test]
    fn what_does_not_change_is_flagged(visible: bool, moved: bool, sized: bool) {
        let base = if visible { 0x14 } else { 0x1C };
        let placed = base | if sized { 0 } else { 0x0801 } | if moved { 0 } else { 2 };
        let wanted = match (moved, sized) {
            (false, false) => Relocation::Same,
            (_, false) => Relocation::Moved { placed },
            (_, true) => Relocation::Sized { calc: placed | 0x1800, placed },
        };
        prop_assert_eq!(relocation(Rewrite { base, moved, sized }), wanted);
    }

    #[test]
    fn a_quiet_show_needs_a_lone_empty_popup(style in styles(), menu: bool, empty: bool, alone: bool) {
        let popup = style & !0x1200_0000 == 0x84CA_0000;
        prop_assert_eq!(quiet_show_case(Quiet { style, menu, empty, alone }).is_ok(), popup && !menu && empty && alone);
    }
}
