//! ウィンドウとメッセージの縦断シナリオ (guest/window.c): クラス、作成と破棄の間に届く
//! メッセージ、再入する SendMessageA、投函の順序と範囲、タイマ、PostQuitMessage。
//!
//! 偽のホストの様々な速さ (命令一つあたりの時間、コンソールへの書き込みの遅れ) の下で、
//! ゲストから見える結果が Windows 実機の出力 (`guest/window.golden`) と同じであることを確かめる。
//! タイマの WM_TIMER は何周期過ぎても一つにまとまるので、時間の進み方で出力は変わらない。

#[cfg(test)]
mod window {
    use kome::Duration;
    use proptest::prelude::*;
    use sake::end::End;
    use sake_host_fake::{Behavior, FakeHost};
    use sake::run::{Options, Outcome};
    use sake_testkit::{WINDOW, WINDOW_EXIT, WINDOW_GOLDEN};
    use sake_windows::Run;

    fn window(behavior: Behavior) -> (Outcome, FakeHost) {
        let mut host = FakeHost::new(behavior);
        let outcome = host.run(WINDOW, Options::default());
        (outcome, host)
    }

    fn text(bytes: &[u8]) -> String {
        String::from_utf8_lossy(bytes).into_owned()
    }

    #[test]
    fn the_default_host_matches_windows() {
        let (outcome, host) = window(Behavior::default());
        assert_eq!(outcome.end, End::Exited { code: WINDOW_EXIT, exception: None }, "{}", text(host.stdout()));
        assert_eq!(text(host.stdout()), text(WINDOW_GOLDEN));
        assert!(host.stderr().is_empty());
    }

    #[test]
    fn the_same_inputs_give_the_same_run() {
        let behavior = Behavior { step_cost: Duration::from_nanos(70_000), latency: Duration::from_nanos(1_000_000), ..Behavior::default() };
        let (first, first_host) = window(behavior);
        let (second, second_host) = window(behavior);
        assert_eq!(first, second);
        assert_eq!(first_host.stdout(), second_host.stdout());
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

        /// 命令が遅くても (一命令で何周期も過ぎても)、書き込みが遅くても、出力は同じ。
        #[test]
        fn any_speed_gives_the_windows_output(step in 0u64..30_000_000, latency in 0u64..40_000_000) {
            let behavior = Behavior { step_cost: Duration::from_nanos(step), latency: Duration::from_nanos(latency), ..Behavior::default() };
            let (outcome, host) = window(behavior);
            prop_assert_eq!(outcome.end, End::Exited { code: WINDOW_EXIT, exception: None });
            prop_assert_eq!(text(host.stdout()), text(WINDOW_GOLDEN));
        }
    }
}
