//! 縦断シナリオ: プロセスで最初の CreateWindowExA の最後のエラーの準備 (onceadjust) (`guest/onceadjust.c`)。
//! 偽のホストの様々な振る舞いの下で、標準出力と終了コードが
//! Windows 実機 (`guest/onceadjust.golden`) と同じ。

#[cfg(test)]
mod onceadjust {
    use sake::end::{End, Unsupported};
    use sake_user32::cases::User32Case;
    use sake_host_fake::{Behavior, FakeHost};
    use sake::run::Options;
    use sake_testkit::synth::{Arg, Call, Dll, program};
    use sake_windows::Run;

    /// user32 の関数 `first` を呼んでから AdjustWindowRect を呼ぶ実行の終わり。
    fn adjust_after(first: &'static str, args: &[Arg]) -> End {
        let calls = [
            Call { dll: Dll::User32, function: first, args: args.to_vec() },
            Call { dll: Dll::User32, function: "AdjustWindowRect", args: vec![Arg::Data(16), Arg::Value(0), Arg::Value(0)] },
        ];
        let mut host = FakeHost::new(Behavior::default());
        host.run(&program(&calls, &[0; 32]), Options::default()).end
    }

    /// 前置きとして測った user32 の関数 (GetKeyboardType) の後なら最初の準備を済ませて TRUE (終了コード) を返し、測っていない関数
    /// (GetCursorPos) の後は準備の状態が分からないので止まる (関数の入口が表の行の FirstUse で観測を進める)。
    #[test]
    fn only_measured_user32_calls_may_come_before_the_first_preparation() {
        assert_eq!(adjust_after("GetKeyboardType", &[Arg::Value(0)]), End::Exited { code: 1, exception: None });
        let unmeasured = Unsupported::Api { api: "AdjustWindowRect", case: User32Case::FirstSharedMetricsCall.into() };
        assert_eq!(adjust_after("GetCursorPos", &[Arg::Data(0)]), End::Unsupported(unmeasured));
    }
}
