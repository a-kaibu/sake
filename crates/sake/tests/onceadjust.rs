//! 縦断シナリオ: プロセスで最初の CreateWindowExA の最後のエラーの準備 (onceadjust) (`guest/onceadjust.c`)。
//! 偽のホストの様々な振る舞いの下で、標準出力と終了コードが
//! Windows 実機 (`guest/onceadjust.golden`) と同じ。

#[cfg(test)]
#[path = "common/behaviors.rs"]
mod behaviors;
#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

#[cfg(test)]
mod onceadjust {
    use super::behaviors::behaviors;
    use proptest::prelude::*;
    use sake::end::{End, Unsupported};
    use sake::win::cases::{Case, User32Case};
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::synth::{Arg, Call, Dll, program};
    use sake_testkit::{ONCEADJUST, ONCEADJUST_EXIT, ONCEADJUST_GOLDEN};

    fn matches_windows(behavior: Behavior) -> Result<(), String> {
        super::scenario::matches_windows(ONCEADJUST, ONCEADJUST_GOLDEN, ONCEADJUST_EXIT, behavior)
    }

    #[test]
    fn the_default_host_matches_windows() {
        assert_eq!(matches_windows(Behavior::default()), Ok(()));
    }

    /// user32 の関数 `first` を呼んでから AdjustWindowRect を呼ぶ実行の終わり。
    fn adjust_after(first: &'static str, args: &[Arg]) -> End {
        let calls = [
            Call { dll: Dll::User32, function: first, args: args.to_vec() },
            Call { dll: Dll::User32, function: "AdjustWindowRect", args: vec![Arg::Data(16), Arg::Value(0), Arg::Value(0)] },
        ];
        let mut host = FakeHost::new(Behavior::default());
        run(&mut host, &program(&calls, &[0; 32]), Options::default()).end
    }

    /// 前置きとして測った user32 の関数 (GetKeyboardType) の後なら最初の準備を済ませて TRUE (終了コード) を返し、測っていない関数
    /// (GetCursorPos) の後は準備の状態が分からないので止まる (関数の入口が表の行の FirstUse で観測を進める)。
    #[test]
    fn only_measured_user32_calls_may_come_before_the_first_preparation() {
        assert_eq!(adjust_after("GetKeyboardType", &[Arg::Value(0)]), End::Exited { code: 1, exception: None });
        let unmeasured = Unsupported::Api { api: "AdjustWindowRect", case: Case::User32(User32Case::FirstSharedMetricsCall) };
        assert_eq!(adjust_after("GetCursorPos", &[Arg::Data(0)]), End::Unsupported(unmeasured));
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 8, ..ProptestConfig::default() })]

        /// どの振る舞いのホストでも、標準出力と終了コードは同じ。
        #[test]
        fn any_working_host_matches_windows(behavior in behaviors()) {
            prop_assert_eq!(matches_windows(behavior), Ok(()));
        }
    }
}
