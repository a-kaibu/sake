//! 知らせの順番。

use proptest::prelude::*;

use super::{Lifecycle, Notice};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn each_notice_comes_once(calls in prop::collection::vec(0_u8..3, 0..12)) {
        let mut lifecycle = Lifecycle::default();
        let told: Vec<Notice> = calls
            .iter()
            .filter_map(|call| match call {
                0 => lifecycle.run(false),
                1 => lifecycle.launch(),
                _ => lifecycle.terminate(),
            })
            .collect();
        let asked = calls.iter().position(|call| *call == 2);
        let launches = calls.iter().take_while(|call| **call != 2).count().min(2);
        let mut expected: Vec<Notice> = [Notice::WillFinishLaunching, Notice::DidFinishLaunching].into_iter().take(launches).collect();
        expected.extend(asked.map(|_| Notice::WillTerminate));
        prop_assert_eq!(told, expected);
        prop_assert_eq!(lifecycle.ran(), calls.contains(&0));
    }

    #[test]
    fn closing_the_last_window_is_asked_once(early in any::<bool>(), yes in any::<bool>()) {
        let mut lifecycle = Lifecycle::new();
        prop_assert_eq!(lifecycle.run(yes), Some(Notice::WillFinishLaunching));
        if early {
            lifecycle.closed_last_window();
        }
        prop_assert_eq!(lifecycle.run(yes), Some(Notice::DidFinishLaunching));
        if !early {
            lifecycle.closed_last_window();
        }
        prop_assert_eq!(lifecycle.run(false), Some(Notice::AskAfterLastWindow));
        prop_assert_eq!(lifecycle.run(yes), yes.then_some(Notice::Terminate));
        prop_assert_eq!(lifecycle.run(yes), None);
    }
}

proptest! {
    #[test]
    fn stop_returns_after_the_next_event(events in prop::collection::vec(0_u8..3, 0..16)) {
        let mut lifecycle = Lifecycle::new();
        prop_assert!(!lifecycle.stop() && !lifecycle.ran());
        lifecycle.run(false);
        prop_assert!(lifecycle.running());
        let (mut asked, mut dispatched) = (false, false);
        for event in events {
            match event {
                0 => {
                    prop_assert!(lifecycle.stop());
                    asked = true;
                }
                1 => {
                    lifecycle.dispatch();
                    dispatched = true;
                }
                _ => {
                    let returns = lifecycle.returns();
                    prop_assert_eq!(returns, asked && dispatched);
                    dispatched = false;
                    if returns {
                        asked = false;
                        prop_assert!(!lifecycle.running() && lifecycle.ran());
                        lifecycle.run(false);
                    }
                }
            }
            prop_assert_eq!(lifecycle.running(), !asked);
        }
    }
}
