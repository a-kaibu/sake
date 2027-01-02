//! 時間を区切って待つ関数は、呼んだ時刻から数える。
//!
//! 実行の側はゲストの時刻を、命令を決まった数だけ実行するごとと眠る前にしかホストから読まない。それより後で始める
//! 待ちの期限を読んだ時刻から数えると、読んでから呼ぶまでに過ぎた時間だけ短く待つ (実ホストでは、API の中の時間が
//! 命令の数に入らないので、`Sleep(100)` がすぐ返った)。

use kome::Duration;
use sake::end::End;
use sake::run::Options;
use sake_host_fake::{Behavior, FakeHost};
use sake_testkit::CRTMKTIME;
use sake_windows::Run;

#[test]
fn a_sleep_counts_from_the_call_however_old_the_last_clock_reading_is() {
    // 一つの命令に 100 マイクロ秒: 時計を読む間の 65536 命令は 6 秒を超え、`Sleep(100)` より長い。
    let mut host = FakeHost::new(Behavior { step_cost: Duration::from_nanos(100_000), ..Behavior::default() });
    let outcome = host.run(CRTMKTIME, Options::default());
    assert_eq!(outcome.end, End::Exited { code: 42, exception: None });
    let out = String::from_utf8_lossy(host.stdout()).into_owned();
    assert!(out.contains("advanced=0x00000001"), "{out}");
}
