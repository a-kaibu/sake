//! 切り替えの呼び出しの順。

use proptest::prelude::*;

use super::*;

fn full(window: u32) -> Full {
    Full { window, style: 1, ex_style: 2, home: [640, 480], presented: false, refresh: 64 }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn the_calls_leave_then_resize_then_cover(leave in any::<bool>(), screen in any::<bool>(), cover in any::<bool>(), style in any::<u32>()) {
        let mut switch = Switch::new(leave.then(|| full(3)), screen.then_some([800, 600]), cover.then(|| full(4)));
        let mut calls = Vec::new();
        while let Some(call) = switch.call() {
            switch.returned(style);
            calls.push(call);
        }
        let mut expected = Vec::new();
        if leave {
            expected.push(ScreenCall::Uncover { window: 3, style: 1, ex_style: 2 });
        }
        if screen {
            expected.push(ScreenCall::Mode { width: 800, height: 600 });
        }
        if cover {
            expected.push(ScreenCall::Cover { window: 4 });
        }
        prop_assert_eq!(calls, expected);
        prop_assert_eq!(switch.covered().map(|covered| covered.style), cover.then_some(style));
    }
}
