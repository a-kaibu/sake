//! 部品の木と窓。

mod covering;

use proptest::prelude::*;

use sake_scene::{Kind as Role, Text};

use super::{Action, Caret, Tuning, Child, Click, Handing, Kind, Opening, Pressed, Refused, Screen, Sends, Style, Target, Toggle, Look, Wiring, Ink, Switch};
use crate::appkit::range::{Amount, Bar, Slider};
use crate::appkit::scene::scene;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn selectable_follows_the_setters(steps in prop::collection::vec((any::<bool>(), any::<bool>()), 0..12)) {
        let mut style = Style::FIELD;
        let mut kept = false;
        for (editable, on) in steps {
            if editable {
                style.editable = on;
            } else {
                style = style.with_selectable(on);
                kept = on;
                prop_assert_eq!(style.selectable(), on);
            }
            let selectable = style.selectable();
            prop_assert_eq!(selectable, style.editable || kept);
        }
    }

    #[test]
    fn showing_a_window_does_not_take_the_keys(style in 0_u64..16) {
        let mut screen = Screen::default();
        screen.open(Opening { window: 1, content: 2, style });
        screen.place(3, Kind::Field { value: Vec::new(), caret: Caret::End, style: Style::FIELD, ink: Ink::default() });
        let added = screen.add(Child { parent: 2, child: 3 });
        prop_assert!(added);
        screen.show(1);
        prop_assert!(screen.windows.get(&1).is_some_and(|window| window.visible && window.closable == (style & 2 != 0)));
        prop_assert_eq!(screen.focus, None);
    }

    #[test]
    fn a_toggle_moves_as_on_macos(value in -3_i64..3, mixed in any::<bool>()) {
        let toggle = Toggle::Two(false).with_mixed(mixed).set(value);
        let expected = if mixed { value.signum() } else { i64::from(value != 0) };
        prop_assert_eq!(toggle.value(), expected);
        let clicked = toggle.clicked().value();
        let next = match (mixed, expected) {
            (false, on) => i64::from(on == 0),
            (true, 0) => -1,
            (true, -1) => 1,
            (true, _) => 0,
        };
        prop_assert_eq!(clicked, next);
        let narrowed = toggle.with_mixed(false).value();
        prop_assert_eq!(narrowed, i64::from(expected != 0));
    }

    #[test]
    fn a_radio_button_turns_off_its_group(others in 0_u64..3, action in 0_u64..2, first in 0_u64..3) {
        let mut screen = Screen::default();
        screen.place(1, Kind::View);
        let last = others.saturating_add(2);
        for at in 2..=last {
            screen.place(at, Kind::Button { title: Vec::new(), wiring: Wiring { target: 9, action }, bezel: 0, toggle: Toggle::Two(false), look: Look::Radio });
            let added = screen.add(Child { parent: 1, child: at });
            prop_assert!(added);
        }
        let chosen = first.min(others).saturating_add(2);
        let done = screen.set_state(2, 1);
        prop_assert!(done);
        let clicked = screen.click(chosen);
        prop_assert!(matches!(clicked, Click::Sends(_)));
        for at in 2..=last {
            let on = matches!(screen.views.get(&at).map(|view| &view.kind), Some(Kind::Button { toggle: Toggle::Two(true), .. }));
            prop_assert_eq!(on, at == chosen || (action == 0 && at == 2));
        }
        let restyled = screen.restyle(chosen, Look::Push);
        prop_assert!(!restyled);
        let allowed = screen.allow_mixed(chosen, true);
        prop_assert!(allowed);
    }

    #[test]
    fn a_first_responder_selects_the_whole_field(first in prop::collection::vec(any::<u16>(), 0..4), typed in prop::collection::vec(any::<u16>(), 1..4)) {
        let mut screen = Screen::default();
        screen.open(Opening { window: 1, content: 2, style: 1 });
        screen.place(3, Kind::Field { value: first, caret: Caret::End, style: Style::FIELD, ink: Ink::default() });
        screen.place(4, Kind::Field { value: Vec::new(), caret: Caret::End, style: Style::LABEL, ink: Ink::default() });
        for child in [3, 4] {
            let added = screen.add(Child { parent: 2, child });
            prop_assert!(added);
        }
        let responds = screen.respond(Handing { window: 1, target: 3 });
        prop_assert!(responds);
        let replaced = screen.type_text(&typed);
        prop_assert_eq!(replaced, Ok(()));
        let assigned = screen.assign(3, vec![7]);
        prop_assert!(assigned);
        let again = screen.type_text(&typed);
        prop_assert_eq!(again, Ok(()));
        let held = matches!(screen.views.get(&3).map(|view| &view.kind), Some(Kind::Field { value, .. }) if *value == typed);
        prop_assert!(held);
        for target in [4, 1, 0] {
            let left = screen.respond(Handing { window: 1, target });
            prop_assert!(left);
            prop_assert_eq!(screen.focus, None);
        }
        let outside = screen.respond(Handing { window: 1, target: 99 });
        prop_assert!(!outside);
    }

    #[test]
    fn a_switch_keeps_the_number_it_was_given(value in any::<i64>()) {
        let mut screen = Screen::default();
        screen.place(1, Kind::Switch { switch: Switch::default(), wiring: Wiring::default() });
        prop_assert_eq!(Switch::default().written(), Vec::<u16>::new());
        let set = screen.set_state(1, value);
        prop_assert!(set);
        let kept = Switch(Some(value));
        prop_assert_eq!(kept.written(), value.to_string().encode_utf16().collect::<Vec<_>>());
        let clicked = screen.click(1);
        if value == -1 {
            prop_assert_eq!(clicked, Click::Mixed);
        } else {
            prop_assert!(matches!(clicked, Click::Sends(Sends::Nothing)));
            let held = matches!(screen.views.get(&1).map(|view| &view.kind), Some(Kind::Switch { switch, .. }) if switch.state() == i64::from(value == 0));
            prop_assert!(held);
        }
    }

    #[test]
    fn each_click_flips_a_button(clicks in 0_usize..8, action in 0_u64..2) {
        let mut screen = Screen::default();
        screen.place(3, Kind::Button { title: Vec::new(), wiring: Wiring { target: 9, action }, bezel: 0, toggle: Toggle::Two(false), look: Look::Push });
        for _ in 0..clicks {
            let clicked = screen.click(3);
            prop_assert!(matches!(clicked, Click::Sends(_)));
        }
        let on = matches!(screen.views.get(&3).map(|view| &view.kind), Some(Kind::Button { toggle: Toggle::Two(true), .. }));
        prop_assert_eq!(on, clicks % 2 == 1);
    }

    #[test]
    fn wiring_decides_what_a_button_sends(target in 0_u64..3, action in 0_u64..3) {
        let sends = Wiring { target, action }.sends();
        match (target, action) {
            (_, 0) => prop_assert_eq!(sends, Sends::Nothing),
            (0, _) => prop_assert_eq!(sends, Sends::Chain),
            _ => prop_assert_eq!(sends, Sends::To(Target(target), Action(action))),
        }
    }

    #[test]
    fn a_view_moves_to_its_new_parent(moves in prop::collection::vec((0_u64..5, 0_u64..5), 0..20)) {
        let mut screen = Screen::default();
        for at in 0..5 {
            screen.place(at, Kind::View);
        }
        for (parent, child) in moves {
            if screen.add(Child { parent, child }) {
                prop_assert_eq!(screen.views.get(&parent).unwrap().subviews.last(), Some(&child));
                prop_assert_eq!(screen.views.get(&child).unwrap().parent, Some(parent));
            }
            let itself = screen.add(Child { parent, child: parent });
            prop_assert!(!itself);
        }
        for (at, view) in &screen.views {
            let holders: Vec<u64> = screen.views.iter().filter(|(_, holder)| holder.subviews.contains(at)).map(|(holder, _)| *holder).collect();
            prop_assert_eq!(holders, view.parent.into_iter().collect::<Vec<_>>());
        }
    }

    #[test]
    fn only_the_last_window_closing_counts(shown in prop::collection::vec(any::<bool>(), 1..5), closed in 0_usize..5) {
        let mut screen = Screen::default();
        for (at, visible) in (0_u64..).zip(&shown) {
            screen.open(Opening { window: at, content: at.wrapping_add(100), style: 0 });
            let window = screen.windows.get(&at).unwrap();
            prop_assert_eq!((&window.title, window.visible), (&Vec::new(), false));
            screen.windows.get_mut(&at).unwrap().visible = *visible;
        }
        let was = shown.get(closed) == Some(&true);
        let others = (0_usize..).zip(&shown).any(|(at, visible)| at != closed && *visible);
        prop_assert_eq!(screen.close(sake_num::len64(closed)), was && !others);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn only_an_empty_field_has_a_known_caret(value in proptest::collection::vec(any::<u16>(), 0..8)) {
        prop_assert_eq!(Caret::after_setting(&value) == Caret::End, value.is_empty());
    }

    #[test]
    fn setting_replaces_the_value(first in proptest::collection::vec(any::<u16>(), 0..8), second in proptest::collection::vec(any::<u16>(), 0..8)) {
        let mut screen = Screen::default();
        screen.place(3, Kind::Field { value: first, caret: Caret::End, style: Style::FIELD, ink: Ink::default() });
        screen.place(4, Kind::Field { value: Vec::new(), caret: Caret::End, style: Style::LABEL, ink: Ink::default() });
        let (field, label) = (screen.views.get(&3).unwrap().serial, screen.views.get(&4).unwrap().serial);
        prop_assert_eq!(screen.put(field, &second), Ok(Pressed::Nothing));
        let kind = Kind::Field { value: second.clone(), caret: Caret::after_setting(&second), style: Style::FIELD, ink: Ink::default() };
        prop_assert_eq!(&screen.views.get(&3).unwrap().kind, &kind);
        prop_assert_eq!(screen.put(label, &second), Err(Refused::NotEditable));
        prop_assert_eq!(screen.put(0, &second), Err(Refused::NotEditable));
    }

    #[test]
    fn typing_goes_to_the_only_field(typed in "[ -~]{0,12}", more in "[ -~]{1,12}") {
        let mut screen = Screen::default();
        screen.open(Opening { window: 1, content: 2, style: 1 });
        screen.place(3, Kind::Field { value: Vec::new(), caret: Caret::End, style: Style::FIELD, ink: Ink::default() });
        screen.place(4, Kind::Button { title: Vec::new(), wiring: Wiring { target: 9, action: 8 }, bezel: 0, toggle: Toggle::Two(false), look: Look::Push });
        for child in [3, 4] {
            let added = screen.add(Child { parent: 2, child });
            prop_assert!(added);
        }
        let units = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
        prop_assert_eq!(screen.type_text(&units(&typed)), Err(Refused::NoFocus));
        screen.order_front(1);
        prop_assert_eq!(screen.type_text(&units(&typed)), Ok(()));
        prop_assert_eq!(screen.type_text(&units(&more)), Ok(()));
        let shown = scene(&screen);
        prop_assert_eq!((shown.windows.len(), shown.windows[0].children.len()), (1, 2));
        let (field, button) = (&shown.windows[0].children[0], &shown.windows[0].children[1]);
        prop_assert!(field.focused && !button.focused);
        prop_assert_eq!(&field.kind, &Role::Edit { value: Some(Text::new(&units(&format!("{typed}{more}")))) });
        let pressed = screen.press(screen.views.get(&4).unwrap().serial);
        prop_assert_eq!(pressed, Ok(Pressed::Send { target: Target(9), action: Action(8), sender: 4 }));
        let same = screen.press(screen.views.get(&3).unwrap().serial);
        prop_assert_eq!(same, Ok(Pressed::Focused));
        prop_assert_eq!(screen.type_text(&units(&more)), Ok(()));
        prop_assert_eq!(screen.press(0), Err(Refused::NotPressable));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn a_range_is_tuned_by_its_own_setters(given in 0.0..1.0_f64, ticks in 0..20_u32) {
        let value = Amount::new(given).unwrap();
        let mut screen = Screen::default();
        screen.place(3, Kind::Slider { slider: Slider::default(), wiring: Wiring::default() });
        screen.place(4, Kind::Bar { bar: Bar::default(), animating: false });
        screen.place(5, Kind::View);
        for tuning in [Tuning::Value(value), Tuning::Low(Amount::ZERO), Tuning::High(Amount::ONE), Tuning::Ticks(ticks), Tuning::OnlyTicks(false)] {
            prop_assert!(screen.tune(3, tuning));
            let other = screen.tune(5, tuning);
            prop_assert!(!other);
        }
        for tuning in [Tuning::Value(value), Tuning::Low(Amount::ZERO), Tuning::High(Amount::HUNDRED), Tuning::Indeterminate(false), Tuning::Spinning(true), Tuning::Increment(value), Tuning::Animate(true)] {
            prop_assert!(screen.tune(4, tuning));
        }
        let (slid, barred) = (screen.tune(3, Tuning::Animate(true)), screen.tune(4, Tuning::Ticks(ticks)));
        prop_assert!(!slid && !barred);
    }

    #[test]
    fn setting_a_slider_sends_its_action(given in -2.0..2.0_f64, action in 1_u64..5) {
        let mut screen = Screen::default();
        screen.place(3, Kind::Slider { slider: Slider::default(), wiring: Wiring { target: 0, action } });
        let serial = screen.views.get(&3).unwrap().serial;
        let text: Vec<u16> = given.to_string().encode_utf16().collect();
        prop_assert_eq!(screen.put(serial, &text), Ok(Pressed::Chain { action: Action(action), sender: 3 }));
        let kept = match screen.views.get(&3).map(|view| &view.kind) {
            Some(Kind::Slider { slider, .. }) => slider.value().get(),
            _ => f64::NAN,
        };
        prop_assert_eq!(kept.to_bits(), given.clamp(0.0, 1.0).to_bits());
        let words: Vec<u16> = "words".encode_utf16().collect();
        prop_assert_eq!(screen.put(serial, &words), Err(Refused::NotNumber));
    }

    #[test]
    fn an_action_without_a_target_starts_at_the_first_responder(focused in any::<bool>()) {
        let mut screen = Screen::default();
        screen.open(Opening { window: 1, content: 2, style: 1 });
        screen.place(3, Kind::Field { value: Vec::new(), caret: Caret::End, style: Style::FIELD, ink: Ink::default() });
        screen.place(4, Kind::View);
        let added = screen.add(Child { parent: 2, child: 3 }) && screen.add(Child { parent: 2, child: 4 });
        prop_assert!(added);
        screen.focus = focused.then_some(3);
        let expected = if focused { vec![3, 2, 1] } else { vec![1] };
        prop_assert_eq!(screen.chain(4), expected);
        prop_assert_eq!(screen.chain(9), Vec::<u64>::new());
    }
}
