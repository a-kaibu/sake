//! 縦断シナリオ: クリティカルセクション (`guest/critsec.c`)。初期化した構造の欄、入り直しと試しの
//! 数え方、他のスレッドが持つ間の待ち (LockCount に待つスレッドが一つ)、二つのスレッドの排他、削除。
//! 偽のホストの様々な振る舞いの下で、標準出力と終了コードが Windows 実機 (`guest/critsec.golden`)
//! と同じで、終わった後に資源が残らない。
//!
//! 一つのスレッドの入る・試す・抜けるの任意の列は、持ち主と入った回数のモデルと同じ結果になり、
//! 持っていないのに抜ける列は、その位置で対応範囲の外として止まる。

#[cfg(test)]
#[path = "common/behaviors.rs"]
mod behaviors;
#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

#[cfg(test)]
mod critsec {
    use super::behaviors::behaviors;
    use proptest::prelude::*;
    use sake::end::{End, Unsupported};
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::synth::{Arg, Call, program};
    use sake_testkit::{CRITSEC, CRITSEC_EXIT, CRITSEC_GOLDEN};

    fn matches_windows(behavior: Behavior) -> Result<(), String> {
        super::scenario::matches_windows(CRITSEC, CRITSEC_GOLDEN, CRITSEC_EXIT, behavior)
    }

    #[test]
    fn the_default_host_matches_windows() {
        assert_eq!(matches_windows(Behavior::default()), Ok(()));
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

        /// どの振る舞いのホストでも (遅れ・短い転送・重複した通知など)、待ちと排他の結果は同じ。
        #[test]
        fn any_working_host_matches_windows(behavior in behaviors()) {
            prop_assert_eq!(matches_windows(behavior), Ok(()));
        }
    }

    /// 一つのスレッドの操作。
    #[derive(Clone, Copy, Debug)]
    enum Op {
        Enter,
        Try,
        Leave,
    }

    impl Op {
        const fn function(self) -> &'static str {
            match self {
                Op::Enter => "EnterCriticalSection",
                Op::Try => "TryEnterCriticalSection",
                Op::Leave => "LeaveCriticalSection",
            }
        }
    }

    /// モデルの答え: 最後の呼び出しの結果 (終了コード)、または止まる関数。
    fn model(ops: &[Op]) -> Result<u32, &'static str> {
        let mut recursion = 0u32;
        let mut last = 0u32;
        for op in ops {
            last = match op {
                Op::Enter => {
                    recursion = recursion.checked_add(1).ok_or("数")?;
                    0
                }
                Op::Try => {
                    recursion = recursion.checked_add(1).ok_or("数")?;
                    1
                }
                Op::Leave => {
                    recursion = recursion.checked_sub(1).ok_or("LeaveCriticalSection")?;
                    0
                }
            };
        }
        Ok(last)
    }

    fn ops() -> impl Strategy<Value = Vec<Op>> {
        proptest::collection::vec(prop_oneof![Just(Op::Enter), Just(Op::Try), Just(Op::Leave)], 0..24)
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

        /// 初期化したセクションへの任意の列は、モデルと同じ値を返すか、モデルと同じ関数で止まる。
        #[test]
        fn a_single_thread_matches_the_model(ops in ops(), delete in any::<bool>()) {
            let section = Arg::Data(0x100);
            let mut calls = vec![Call { function: "InitializeCriticalSection", args: vec![section] }];
            calls.extend(ops.iter().map(|op| Call { function: op.function(), args: vec![section] }));
            if delete {
                calls.push(Call { function: "DeleteCriticalSection", args: vec![section] });
            }
            let mut host = FakeHost::new(Behavior::default());
            let outcome = run(&mut host, &program(&calls, &[]), Options { step_limit: 200_000, ..Options::default() });
            match model(&ops) {
                // 削除は自分が持つセクションにもでき、値を返さない (0)。
                Ok(code) => prop_assert_eq!(outcome.end, End::Exited { code: if delete { 0 } else { code }, exception: None }),
                Err(api) => prop_assert!(
                    matches!(outcome.end, End::Unsupported(Unsupported::Api { api: got, .. }) if got == api),
                    "{:?}", outcome.end
                ),
            }
        }
    }

    /// 初期化していないセクションへの操作は、実機の規則に従う (membad プローブの cs 系):
    /// 入るのはデバッグ情報の連鎖を辿って access violation、抜けるのは音もなく済む。
    /// (Try は測っていないので対応範囲の外のまま。)
    #[test]
    fn an_uninitialized_section_is_unsupported() {
        // アドレス 0x100 のメモリはプログラムの置き場では 0 — ゼロの欄のセクション。
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, &program(&[Call { function: Op::Enter.function(), args: vec![Arg::Data(0x100)] }], &[]), Options::default());
        assert!(matches!(outcome.end, End::Exited { exception: Some(_), .. }), "enter: {:?}", outcome.end);
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, &program(&[Call { function: Op::Leave.function(), args: vec![Arg::Data(0x100)] }], &[]), Options::default());
        assert!(!matches!(outcome.end, End::Unsupported(_)), "leave: {:?}", outcome.end);
    }
}
