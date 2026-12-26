//! 知らせの順番。

use proptest::prelude::*;

use super::{Lifecycle, Notice};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn each_notice_comes_once(calls in prop::collection::vec(any::<bool>(), 0..12)) {
        let mut lifecycle = Lifecycle::default();
        let told: Vec<Notice> = calls.iter().filter_map(|terminate| if *terminate { lifecycle.terminate() } else { lifecycle.run(false) }).collect();
        let asked = calls.iter().position(|terminate| *terminate);
        let launches = calls.iter().take_while(|terminate| !**terminate).count().min(2);
        let mut expected: Vec<Notice> = [Notice::WillFinishLaunching, Notice::DidFinishLaunching].into_iter().take(launches).collect();
        expected.extend(asked.map(|_| Notice::WillTerminate));
        prop_assert_eq!(told, expected);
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
