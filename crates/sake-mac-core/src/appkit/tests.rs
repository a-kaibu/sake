//! 知らせの順番。

use proptest::prelude::*;

use super::{Lifecycle, Notice};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn each_notice_comes_once(calls in prop::collection::vec(any::<bool>(), 0..12)) {
        let mut lifecycle = Lifecycle::default();
        let told: Vec<Notice> = calls.iter().filter_map(|terminate| if *terminate { lifecycle.terminate() } else { lifecycle.launch() }).collect();
        let asked = calls.iter().position(|terminate| *terminate);
        let launches = calls.iter().take_while(|terminate| !**terminate).count().min(2);
        let mut expected: Vec<Notice> = [Notice::WillFinishLaunching, Notice::DidFinishLaunching].into_iter().take(launches).collect();
        expected.extend(asked.map(|_| Notice::WillTerminate));
        prop_assert_eq!(told, expected);
    }
}
