//! 期限の処理の分割: kome が一度の advance で処理する期限の数 (`Limits::advance_batch`) を変えても、
//! 同じホストの振る舞い (論理時刻・完了・入力) の下では、ゲストの結果・命令の数・終わった時刻が変わらない
//! (レビュー ada52fb7 §1 P1)。
//!
//! `guest/deadlines.c` は、眠るスレッドの期限 (10 ミリ秒) と、イベントを待つスレッドの期限 (20 ミリ秒) が
//! 過ぎた後で主のスレッドがイベントを立てる。期限を一件ずつ処理しても、イベントを立てる前に両方の期限を
//! 処理し終えるので、待ちの結果は WAIT_TIMEOUT (0x102)。
//! `guest/headless.c` は記憶域の要求の完了 (ホストの振る舞いで遅れ・分割が変わる) を混ぜて確かめる。

#[cfg(test)]
#[path = "common/behaviors.rs"]
mod behaviors;

#[cfg(test)]
mod deadlines {
    use super::behaviors::behaviors;
    use core::num::NonZeroU32;
    use kome::{Duration, Limits};
    use proptest::prelude::*;
    use sake::end::End;
    use sake_host_fake::{Behavior, FakeHost};
    use sake::run::{Options, Outcome};
    use sake_testkit::{DEADLINES, HEADLESS, HEADLESS_DATA};
    use sake_windows::Run;

    /// 一度に処理する期限の数を `batch` にして `exe` を動かした結果と標準出力。
    fn ran(exe: &[u8], behavior: Behavior, batch: u32) -> (Outcome, Vec<u8>) {
        let mut host = FakeHost::new(behavior);
        host.add_file("data.txt", HEADLESS_DATA);
        let batch = NonZeroU32::new(batch).unwrap();
        let outcome = host.run(exe, Options { limits: Limits::DEFAULT.with_advance_batch(batch), ..Options::default() });
        (outcome, host.stdout().to_vec())
    }

    /// 期限を一件ずつ処理しても、主のスレッドがイベントを立てる前に、過ぎた期限を全て処理し終える。
    #[test]
    fn every_batch_size_times_out_the_wait_before_the_event_is_set() {
        // 一つの命令に 1 マイクロ秒: 主のスレッドの計算 (時計を読む間隔 65536 命令より多い十数万命令) は、二つの期限を越える。
        let behavior = Behavior { step_cost: Duration::from_nanos(1000), ..Behavior::default() };
        let whole = ran(DEADLINES, behavior, Limits::DEFAULT.advance_batch().get());
        assert_eq!(whole.0.end, End::Exited { code: 0, exception: None });
        assert_eq!(String::from_utf8_lossy(&whole.1), "waited=0x00000102\r\n");
        for batch in [1, 2, 3, 4, 64, 1024] {
            assert_eq!(ran(DEADLINES, behavior, batch), whole, "advance_batch = {batch}");
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 32, ..ProptestConfig::default() })]

        /// どの振る舞いのホストでも、期限の処理をどう分けても、結果・命令の数・時刻・出力が同じ。
        #[test]
        fn splitting_deadlines_changes_no_outcome(behavior in behaviors(), batch in 1u32..8, headless in any::<bool>()) {
            let exe = if headless { HEADLESS } else { DEADLINES };
            let whole = ran(exe, behavior, Limits::DEFAULT.advance_batch().get());
            prop_assert!(matches!(whole.0.end, End::Exited { .. }), "{:?}", whole.0.end);
            prop_assert_eq!(ran(exe, behavior, batch), whole);
        }
    }
}
