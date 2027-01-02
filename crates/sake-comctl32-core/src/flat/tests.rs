//! 平らなスクロールバーの答えと渡し方の性質。

use super::{Forward, Sent, Window, forward, prop_answer};
use proptest::prelude::{ProptestConfig, Strategy, any, prop_assert_eq, prop_oneof, proptest};

/// 測った性質の番号と、その近くと、どの値も。
fn indices() -> impl Strategy<Value = u32> {
    prop_oneof![(0u32..11).prop_map(|bit| 1 << bit), 0u32..0x400, any::<u32>()]
}

/// 渡し方の変わるメッセージと、どの値も。
fn messages() -> impl Strategy<Value = u32> {
    prop_oneof![0x80u32..0x86, any::<u32>()]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_procedure_is_replaced_once_and_released_only_while_used(present: bool, active: bool, adjusted: bool) {
        let installed = present.then_some(super::Installed { active, adjusted });
        let init = match (present, active) {
            (false, _) => super::Init::Replace,
            (true, false) => super::Init::Reactivate,
            (true, true) => super::Init::Nothing,
        };
        prop_assert_eq!(super::initialize(installed), init);
        let release = match (present && active, adjusted) {
            (false, _) => Some(super::Uninit::Idle),
            (true, false) => Some(super::Uninit::Release),
            (true, true) => None,
        };
        prop_assert_eq!(super::uninitialize(installed), release);
    }

    #[test]
    fn setting_a_property_changes_only_it(index in indices(), value: u32) {
        let before = super::Props::INITIAL;
        let after = before.with(super::Setting { index, value });
        let read = |props: super::Props, at: u32| super::prop_read(super::PropAsk { index: at, set: Some(props) });
        for at in [0x40u32, 0x80, 0x100, 0x200] {
            let expected = if at == index { Some(super::PropRead { value, answer: 1 }) } else { read(before, at) };
            prop_assert_eq!(read(after, at), expected);
        }
    }

    #[test]
    fn an_unpatched_window_reads_zero(index in indices()) {
        let measured = index.is_power_of_two() && index <= 0x2000;
        prop_assert_eq!(super::prop_read(super::PropAsk { index, set: None }), measured.then_some(super::PropRead { value: 0, answer: 0 }));
    }

    #[test]
    fn only_the_measured_properties_are_answered(version6: bool, index in indices(), initialized: bool) {
        let measured = [0x40u32, 0x80, 0x100, 0x200].contains(&index);
        let expected = if version6 { Some(0) } else { measured.then_some(u32::from(initialized)) };
        prop_assert_eq!(prop_answer(Window { version6, initialized }, index), expected);
    }

    #[test]
    fn messages_go_to_the_old_procedure_as_measured(message in messages(), wparam in prop_oneof![0u32..3, any::<u32>()], adjusted: bool) {
        let expected = match (message, wparam, adjusted) {
            (0x83, 1, true) => Some(Forward::Twice),
            (0x83, 1, false) => Some(Forward::Plain),
            (0x83, _, _) => None,
            (0x82, _, _) => Some(Forward::Last),
            _ => Some(Forward::Plain),
        };
        prop_assert_eq!(forward(Sent { message, wparam }, adjusted), expected);
    }
}
