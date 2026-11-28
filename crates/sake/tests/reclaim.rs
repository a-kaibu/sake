//! 実行の終わりと、ホストの再利用。
//!
//! - どの終わり方 (命令の上限、ホストの失敗、実行できるスレッドが無い、止める) でも、終わった
//!   後にホストのファイルが開いたまま残らない。
//! - 前の実行の要求が、取消の後に遅れて終端しても、同じホストで始めた次の実行はその終端を
//!   受け取らない (実行ごとに識別が違う)。

use kome::{Budget, Duration, Limits};
use proptest::prelude::*;
use sake::end::End;
use sake::host::{Sound, SoundStream, StorageError};
use sake::host::fake::{Behavior, CancelPolicy, FakeHost};
use sake::run::{Options, Reference, run};
use sake::session::{Advanced, Flow, Session, Slice, Started, Wait};
use sake::trace::{self, Event};
use sake_testkit::{HEADLESS, HEADLESS_DATA, HEADLESS_EXIT};

fn host(behavior: Behavior, data: &[u8]) -> FakeHost {
    let mut host = FakeHost::new(behavior);
    host.add_file("data.txt", data);
    host
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// 最後まで動かしたときの命令の数。
fn whole_steps() -> u64 {
    static STEPS: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *STEPS.get_or_init(|| {
        let mut host = host(Behavior::default(), HEADLESS_DATA);
        let outcome = run(&mut host, HEADLESS, Options::default());
        assert_eq!(outcome.end, End::Exited { code: HEADLESS_EXIT, exception: None });
        outcome.steps
    })
}

fn behavior(latency: u64, ignore: bool) -> Behavior {
    Behavior {
        latency: Duration::from_nanos(latency),
        cancel: if ignore { CancelPolicy::Ignore } else { CancelPolicy::Honor },
        ..Behavior::default()
    }
}

#[test]
fn a_host_failure_and_a_hang_return_every_host_file() {
    let mut failing = host(Behavior { fail: Some(StorageError::Failed), ..Behavior::default() }, HEADLESS_DATA);
    let outcome = run(&mut failing, HEADLESS, Options::default());
    assert_eq!(outcome.end, End::Host(StorageError::Failed));
    assert_eq!(failing.open_files(), 0, "ホストの失敗で終わった後に開いたまま");
    let mut hung = host(Behavior::default(), HEADLESS_DATA);
    let options = Options { limits: Limits::DEFAULT.with_threads(1), ..Options::default() };
    let outcome = run(&mut hung, HEADLESS, options);
    assert_eq!(outcome.end, End::Hung);
    assert_eq!(hung.open_files(), 0, "実行できるスレッドが無くて終わった後に開いたまま");
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 32, ..ProptestConfig::default() })]

    /// 命令の上限がどこでも、終わった後にホストのファイルが開いたまま残らない。
    #[test]
    fn a_step_limit_anywhere_returns_every_host_file(at in 0u64..1000, latency in 0u64..5_000_000, ignore in any::<bool>()) {
        let limit = 1u64.max(whole_steps().wrapping_mul(at).wrapping_div(1000));
        let mut host = host(behavior(latency, ignore), HEADLESS_DATA);
        let outcome = run(&mut host, HEADLESS, Options { step_limit: limit, ..Options::default() });
        prop_assert!(matches!(outcome.end, End::StepLimit | End::Exited { .. }), "{:?}", outcome.end);
        prop_assert_eq!(host.open_files(), 0);
    }

    /// どこで止めても、止めた後にホストのファイルが開いたまま残らず、出していた要求には取消を
    /// 求める。ファイルを開いているのは実行の終わり近くなので、終わりから数えて止める位置を選び、
    /// 実行権を細かく区切って、待つ代わりに返せば要求を出したまま止められる。
    #[test]
    fn cancelling_anywhere_returns_every_host_file(back in 0u64..4000, latency in 0u64..5_000_000, ignore in any::<bool>(), sleep in any::<bool>()) {
        let steps = 1u64.max(whole_steps().saturating_sub(back));
        let options = Options { limits: Limits::DEFAULT.with_quantum(Budget::new(50)), ..Options::default() };
        let wait = if sleep { Wait::Sleep } else { Wait::Return };
        let session = match Session::start(host(behavior(latency, ignore), HEADLESS_DATA), Reference, HEADLESS, options, Flow::default()) {
            Started::Running(session) => session,
            Started::Ended(ended) => panic!("起動で終わった: {:?}", ended.outcome),
        };
        let ended = match session.advance(Slice { steps, wait }) {
            Advanced::Paused(session, _) => {
                let requests = u64::try_from(session.status().requests).unwrap_or(u64::MAX);
                let cancels = session.host().cancels();
                let ended = session.cancel();
                prop_assert_eq!(&ended.outcome.end, &End::Cancelled);
                prop_assert!(ended.host.cancels().saturating_sub(cancels) >= requests, "出していた要求 {} に取消を求めていない", requests);
                ended
            }
            Advanced::Ended(ended) => ended,
        };
        prop_assert_eq!(ended.host.open_files(), 0);
    }
}

/// 開いた音の流れのうち、閉じていないもの。
fn open_streams(host: &FakeHost) -> Vec<SoundStream> {
    let mut open = Vec::new();
    for sound in host.sounds() {
        match sound {
            Sound::Open { stream, .. } => open.push(*stream),
            Sound::Close { stream } => open.retain(|known| known != stream),
            Sound::Play { .. } => {}
        }
    }
    open
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 16, ..ProptestConfig::default() })]

    /// 音声のシナリオを命令の上限でどこで止めても、開いた音の流れは全て閉じる。
    #[test]
    fn a_step_limit_anywhere_closes_every_sound_stream(at in 0u64..1000) {
        static STEPS: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
        let whole = *STEPS.get_or_init(|| {
            let mut host = FakeHost::new(Behavior::default());
            run(&mut host, sake_testkit::AUDIO, Options::default()).steps
        });
        let limit = 1u64.max(whole.wrapping_mul(at).wrapping_div(1000));
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, sake_testkit::AUDIO, Options { step_limit: limit, ..Options::default() });
        prop_assert!(matches!(outcome.end, End::StepLimit | End::Exited { .. }), "{:?}", outcome.end);
        prop_assert_eq!(open_streams(&host), Vec::new());
    }
}

/// 最初の読み出しを出した直後に命令の上限で止めた実行のホスト。止めた要求は取消を無視して、
/// 後から (次の実行の間に) 終端する。
fn stopped_after_the_first_read() -> FakeHost {
    let stopped = |limit: u64| {
        let mut host = host(slow(), HEADLESS_DATA);
        let outcome = run(&mut host, HEADLESS, Options { step_limit: limit, ..Options::default() });
        assert_eq!(outcome.end, End::StepLimit, "上限 {limit} で読み出しを出す前に終わった");
        host
    };
    // 出した要求の数は上限につれて減らないので、二分探索で探す。
    let (mut low, mut high) = (1u64, whole_steps());
    while low < high {
        let middle = low.wrapping_add(high.wrapping_sub(low).wrapping_div(2));
        if stopped(middle).submitted() > 0 { high = middle } else { low = middle.wrapping_add(1) }
    }
    let host = stopped(low);
    assert_eq!(host.submitted(), 1);
    host
}

fn slow() -> Behavior {
    Behavior { latency: Duration::from_nanos(1_000_000_000), cancel: CancelPolicy::Ignore, ..Behavior::default() }
}

/// 読み出しの途中で止めた実行のホストで次の実行を始め、止めた要求が後から (取消を無視して)
/// 終端しても、次の実行は自分の読み出しの結果を受け取る。
#[test]
fn a_reused_host_does_not_give_an_old_completion_to_a_new_run() {
    let changed: Vec<u8> = HEADLESS_DATA.to_ascii_uppercase();
    assert_ne!(changed.as_slice(), HEADLESS_DATA);
    let mut reused = stopped_after_the_first_read();
    let before = reused.stdout().len();
    reused.add_file("data.txt", &changed);
    let outcome = run(&mut reused, HEADLESS, Options::default());
    let mut fresh = host(slow(), &changed);
    let expected = run(&mut fresh, HEADLESS, Options::default());
    assert_eq!(outcome.end, expected.end);
    assert_eq!(text(&reused.stdout()[before..]), text(fresh.stdout()), "前の実行の読み出しの結果を受け取った");
    assert_eq!(reused.open_files(), 0);
}

/// 再利用したホストの上の実行を記録すると、前の実行の要求の (遅れた) 終端も記録に入る。
/// 再生はそれを、この実行が受けていない要求の食い違いとせず、実行統括と同じく捨てて、
/// 記録と同じ結果になる。
#[test]
fn a_run_on_a_reused_host_replays_with_the_old_completion_in_its_record() {
    let mut reused = stopped_after_the_first_read();
    let (outcome, trace, _) = trace::record(&mut reused, HEADLESS, Options::default());
    assert_eq!(outcome.end, End::Exited { code: HEADLESS_EXIT, exception: None });
    let Some(Event::Begin { instance }) = trace.events.iter().find(|event| matches!(event, Event::Begin { .. })) else { panic!("記録に開始が無い") };
    let old = trace.events.iter().any(|event| matches!(event, Event::Poll { finished: Some(polled), .. } if polled.ticket.io.issuer != *instance));
    assert!(old, "前の実行の終端が記録に入っていない (試験が前提を作れていない)");
    let replayed = trace::replay(&trace, HEADLESS, Options::default()).map_err(|error| format!("{error:?}"));
    assert_eq!(replayed.map(|outcome| outcome.end), Ok(outcome.end));
}
