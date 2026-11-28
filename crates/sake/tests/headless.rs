//! 縦断シナリオ: メモリを確保し、小さなファイルを読み、待機し、終了する。
//!
//! 同じ実行ファイルを、偽のホストの様々な振る舞い (遅れ、短い転送、重複した通知、失敗、
//! 取消の無視) と、資源の上限の下で動かす。ゲストから見える結果が Windows 実機の出力
//! (`guest/headless.golden`) と同じであること、終わった後に資源が残らないことを確かめる。

use kome::{Duration, Limits};
use proptest::prelude::*;
use sake::end::{End, Exception};
use sake::host::StorageError;
use sake::host::fake::{Behavior, CancelPolicy, FakeHost};
use sake::run::{Options, Outcome, run};
use sake::win::error::STATUS_ACCESS_VIOLATION;
use sake_testkit::{EXIT_DURING_READ, HEADLESS, HEADLESS_DATA, HEADLESS_EXIT, HEADLESS_GOLDEN};

fn host(behavior: Behavior) -> FakeHost {
    let mut host = FakeHost::new(behavior);
    host.add_file("data.txt", HEADLESS_DATA);
    host
}

fn headless(behavior: Behavior, options: Options) -> (Outcome, FakeHost) {
    let mut host = host(behavior);
    let outcome = run(&mut host, HEADLESS, options);
    (outcome, host)
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// 終わった後に、ホストにも開いたファイルが残っていない。
fn assert_closed(host: &FakeHost) {
    assert_eq!(host.open_files(), 0, "ホストのファイルが開いたまま");
    assert!(host.stderr().is_empty(), "標準エラー: {}", text(host.stderr()));
}

#[test]
fn the_default_host_matches_windows() {
    let (outcome, host) = headless(Behavior::default(), Options::default());
    assert_eq!(outcome.end, End::Exited { code: HEADLESS_EXIT, exception: None });
    assert_eq!(text(host.stdout()), text(HEADLESS_GOLDEN));
    assert_closed(&host);
}

#[test]
fn the_same_inputs_give_the_same_run() {
    let behavior = Behavior { latency: Duration::from_nanos(3_000_000), chunk: Some(3), ..Behavior::default() };
    let (first, first_host) = headless(behavior, Options::default());
    let (second, second_host) = headless(behavior, Options::default());
    assert_eq!(first, second);
    assert_eq!(first_host.stdout(), second_host.stdout());
    assert_eq!(first_host.submitted(), second_host.submitted());
}

#[test]
fn short_transfers_are_continued_until_the_request_is_whole() {
    for chunk in 1..=9 {
        let behavior = Behavior { chunk: Some(chunk), ..Behavior::default() };
        let (outcome, host) = headless(behavior, Options::default());
        assert_eq!(outcome.end, End::Exited { code: HEADLESS_EXIT, exception: None }, "chunk {chunk}");
        assert_eq!(text(host.stdout()), text(HEADLESS_GOLDEN), "chunk {chunk}");
        assert_closed(&host);
    }
}

#[test]
fn duplicate_completions_are_ignored() {
    let behavior = Behavior { duplicate: true, chunk: Some(4), ..Behavior::default() };
    let (outcome, host) = headless(behavior, Options::default());
    assert_eq!(outcome.end, End::Exited { code: HEADLESS_EXIT, exception: None });
    assert_eq!(text(host.stdout()), text(HEADLESS_GOLDEN));
    assert_closed(&host);
}

#[test]
fn slow_storage_does_not_change_the_result_and_time_passes() {
    let behavior = Behavior { latency: Duration::from_nanos(50_000_000), ..Behavior::default() };
    let (outcome, host) = headless(behavior, Options::default());
    assert_eq!(outcome.end, End::Exited { code: HEADLESS_EXIT, exception: None });
    assert_eq!(text(host.stdout()), text(HEADLESS_GOLDEN));
    // 3 回の読み出しと 10 ミリ秒の待機。
    assert!(outcome.time.nanos() >= 160_000_000, "{:?}", outcome.time);
    assert_closed(&host);
}

#[test]
fn a_denied_read_fails_inside_the_guest() {
    let behavior = Behavior { fail: Some(StorageError::AccessDenied), ..Behavior::default() };
    let (outcome, host) = headless(behavior, Options::default());
    assert_eq!(outcome.end, End::Exited { code: HEADLESS_EXIT, exception: None });
    let stdout = text(host.stdout());
    assert!(stdout.contains("read.ok=0x00000000\r\nread.count=0x00000000\r\n"), "{stdout}");
    assert!(stdout.ends_with("headless: done\r\n"), "{stdout}");
    assert_closed(&host);
}

#[test]
fn an_unmappable_host_failure_stops_the_run() {
    let behavior = Behavior { fail: Some(StorageError::Failed), ..Behavior::default() };
    let (outcome, _) = headless(behavior, Options::default());
    assert_eq!(outcome.end, End::Host(StorageError::Failed));
}

#[test]
fn a_thread_limit_leaves_the_guest_waiting_for_nobody() {
    // スレッドを作れないと、イベントを通知する者がいない。ゲストは永久に待ち、実行は
    // 「実行できるスレッドも、待っている出来事も無い」で止まる。
    let options = Options { limits: Limits::DEFAULT.with_threads(1), ..Options::default() };
    let (outcome, host) = headless(Behavior::default(), options);
    assert_eq!(outcome.end, End::Hung);
    let stdout = text(host.stdout());
    assert!(stdout.ends_with("wait.timeout=0x00000102\r\n"), "{stdout}");
}

#[test]
fn a_memory_limit_ends_the_guest_with_an_access_violation() {
    // 確保に失敗したゲストは NULL を読み、処理されない例外で終わる。
    // イメージ、最初のスレッドのスタック、プロセスとスレッドの環境の 2 ページは置けるが、
    // ゲストが求める 64 KiB は置けない上限。
    let image = sake::pe::parse(HEADLESS).map_err(|error| format!("{error:?}")).unwrap();
    let stack = sake::guest::align_up(image.stack_reserve, sake::guest::GRANULE).unwrap();
    let before = u64::from(image.size()) + u64::from(stack) + 2 * u64::from(sake::guest::PAGE);
    let limit = before + u64::from(sake::guest::GRANULE) - u64::from(sake::guest::PAGE);
    let options = Options { limits: Limits::DEFAULT.with_backing_bytes(limit), ..Options::default() };
    let (outcome, host) = headless(Behavior::default(), options);
    let End::Exited { code, exception: Some(Exception { code: raised, address, eip: _ }) } = outcome.end else {
        panic!("{:?}", outcome.end);
    };
    assert_eq!((code, raised, address), (STATUS_ACCESS_VIOLATION, STATUS_ACCESS_VIOLATION, Some(0)));
    assert!(text(host.stdout()).contains("alloc.ok=0x00000000\r\n"));
    assert_closed(&host);
}

#[test]
fn a_step_limit_stops_the_run() {
    let options = Options { step_limit: 1000, ..Options::default() };
    let (outcome, _) = headless(Behavior::default(), options);
    assert_eq!(outcome.end, End::StepLimit);
    assert_eq!(outcome.steps, 1000);
}

fn exit_during_read(cancel: CancelPolicy) -> (Outcome, FakeHost) {
    let mut host = host(Behavior { latency: Duration::from_nanos(1_000_000_000), cancel, ..Behavior::default() });
    let outcome = run(&mut host, EXIT_DURING_READ, Options::default());
    (outcome, host)
}

#[test]
fn a_process_exit_cancels_a_pending_read() {
    let (outcome, host) = exit_during_read(CancelPolicy::Honor);
    assert_eq!(outcome.end, End::Exited { code: 3, exception: None });
    assert_eq!(text(host.stdout()), "main: started\r\nmain: exit\r\n");
    assert_eq!(host.cancels(), 1);
    // 取消に応じたので、読み出しの遅れを待たずに回収した。
    assert!(outcome.time.nanos() < 1_000_000_000, "{:?}", outcome.time);
    assert_closed(&host);
}

#[test]
fn a_read_that_ignores_cancellation_is_reclaimed_when_it_finishes() {
    let (outcome, host) = exit_during_read(CancelPolicy::Ignore);
    assert_eq!(outcome.end, End::Exited { code: 3, exception: None });
    assert_eq!(text(host.stdout()), "main: started\r\nmain: exit\r\n");
    assert!(outcome.time.nanos() >= 1_000_000_000, "{:?}", outcome.time);
    assert_closed(&host);
}

fn behaviors() -> impl Strategy<Value = Behavior> {
    (0u64..20_000_000, proptest::option::of(1u32..32), any::<bool>(), 0u64..2_000, any::<bool>()).prop_map(
        |(latency, chunk, duplicate, step_cost, ignore)| Behavior {
            latency: Duration::from_nanos(latency),
            chunk,
            fail: None,
            cancel: if ignore { CancelPolicy::Ignore } else { CancelPolicy::Honor },
            duplicate,
            step_cost: Duration::from_nanos(step_cost),
            halt_after: None,
        },
    )
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 48, ..ProptestConfig::default() })]

    /// 失敗しないホストなら、どの遅れ・転送の長さ・重複・実行の速さでも Windows と同じ出力になる。
    #[test]
    fn any_working_host_matches_windows(behavior in behaviors(), quantum in 1u64..5_000) {
        let options = Options { limits: Limits::DEFAULT.with_quantum(kome::Budget::new(quantum)), ..Options::default() };
        let (outcome, host) = headless(behavior, options);
        prop_assert_eq!(outcome.end, End::Exited { code: HEADLESS_EXIT, exception: None });
        prop_assert_eq!(text(host.stdout()), text(HEADLESS_GOLDEN));
        prop_assert_eq!(host.open_files(), 0);
    }
}
