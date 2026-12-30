//! どう区切っても、同じ実行になる。

use kome::{Duration, Instant};
use proptest::prelude::*;
use crate::gui_events::event;
use sake::end::End;
use sake_host_fake::{Behavior, FakeHost, Timing};
use sake::host::Written;
use sake::run::{CodePage, Options, Program, Reference, Stdin};
use sake::run::{Pause, Requests, Slice, Wait};
use sake::session::{Advanced, Fed, Feed, Flow};
use sake_windows::{Run, Session};
use sake_testkit::{DLL, DLL_EXIT, DLL_GOLDEN, EXIT_DURING_READ, GUI, GUI_EXIT, GUI_GOLDEN, HEADLESS, HEADLESS_EXIT, HEADLESS_GOLDEN, INPUT, INPUT_EXIT, INPUT_GOLDEN};
use slices::Slices;
use crate::tools::*;

#[test]
fn the_headless_scenario_through_a_session_matches_windows() {
    let session = start(HEADLESS, host(Behavior::default()), Options::default(), Flow::default());
    let (ended, taken) = drive(session, &Slices::new(vec![u64::MAX]).unwrap(), Wait::Sleep);
    assert_eq!(ended.outcome.end, End::Exited { code: HEADLESS_EXIT, exception: None });
    assert_eq!(String::from_utf8_lossy(ended.host.stdout()), String::from_utf8_lossy(HEADLESS_GOLDEN));
    assert!(taken.is_empty());
}

#[test]
fn the_gui_scenario_through_a_session_matches_windows() {
    let session = start(GUI, FakeHost::new(Behavior::default()), Options { code_page: CodePage::Western, ..Options::default() }, Flow::default());
    let (ended, taken) = drive(session, &Slices::new(vec![10_000]).unwrap(), Wait::Return);
    assert_eq!(ended.outcome.end, End::Exited { code: GUI_EXIT, exception: None });
    assert_eq!(String::from_utf8_lossy(ended.host.stdout()), String::from_utf8_lossy(GUI_GOLDEN));
    // 出力は接続が持ち、ホストへは渡さない。
    assert!(ended.host.outputs().is_empty());
    let (_, expected) = reference(GUI, FakeHost::new(Behavior::default()), Options { code_page: CodePage::Western, ..Options::default() });
    same_outputs(&taken, &expected);
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 12, ..ProptestConfig::default() })]

    /// どう区切っても、待たずに返しても、run と同じ実行。
    #[test]
    fn any_slicing_runs_the_same(slices in slicing(), wait in prop_oneof![Just(Wait::Sleep), Just(Wait::Return)], latency in 0u64..20_000_000, translated in any::<bool>()) {
        let behavior = Behavior { latency: Duration::from_nanos(latency), ..Behavior::default() };
        for (exe, options) in [(HEADLESS, Options::default()), (GUI, Options::default()), (INPUT, Options::default())] {
            let (outcome, expected) = reference(exe, host(behavior), options);
            let (ended, taken) = if translated {
                drive(start_with(jit(), exe, host(behavior), options, Flow::default()), &slices, wait)
            } else {
                drive(start(exe, host(behavior), options, Flow::default()), &slices, wait)
            };
            prop_assert_eq!(&ended.outcome, &outcome);
            prop_assert_eq!(ended.host.stdout(), expected.stdout());
            same_outputs(&taken, &expected);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 12, ..ProptestConfig::default() })]

    /// 終端の時刻を前もって答えないホスト (非同期の読み出しの実ホスト) でも、どう区切っても、眠っても返しても、
    /// 時刻を答えるホストの run と同じ実行 (終わり方・命令の数・時刻・出力) になり、時計を進めずに要求も
    /// 終端しない待ち (空回り) は一度も無い。止まったと取り違えることも、回り続けることも無い。
    #[test]
    fn unannounced_completions_give_the_same_run_without_idle_waits(slices in slicing(), wait in prop_oneof![Just(Wait::Sleep), Just(Wait::Return)], latency in 1u64..20_000_000, translated in any::<bool>()) {
        let announced = Behavior { latency: Duration::from_nanos(latency), ..Behavior::default() };
        let unannounced = Behavior { timing: Timing::Unannounced, ..announced };
        // EXIT_DURING_READ は、読み出しを待つ間に 10 ms の待ちが切れる (時刻の分からない要求より先の期限)。
        for exe in [HEADLESS, GUI, EXIT_DURING_READ] {
            let (outcome, expected) = reference(exe, host(announced), Options::default());
            let (direct, direct_host) = reference(exe, host(unannounced), Options::default());
            prop_assert_eq!(&direct, &outcome);
            prop_assert_eq!(direct_host.idle_awaits(), 0);
            let (ended, taken) = if translated {
                drive(start_with(jit(), exe, host(unannounced), Options::default(), Flow::default()), &slices, wait)
            } else {
                drive(start(exe, host(unannounced), Options::default(), Flow::default()), &slices, wait)
            };
            prop_assert_eq!(&ended.outcome, &outcome);
            prop_assert_eq!(ended.host.stdout(), expected.stdout());
            prop_assert_eq!(ended.host.idle_awaits(), 0);
            same_outputs(&taken, &expected);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 12, ..ProptestConfig::default() })]

    /// 0 命令の区切りは、何度続けても命令を実行せず、時刻も進めずに Budget で返る。その後で正の区切りを
    /// 渡せば run と同じ実行になる。
    #[test]
    fn zero_slices_run_nothing(zeros in 1usize..16, translated in any::<bool>()) {
        if translated { zero_then_finish(jit(), zeros)? } else { zero_then_finish(Reference, zeros)? }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 12, ..ProptestConfig::default() })]

    /// 接続から渡した入力は、ホストが同じ時刻に届けた入力と同じ実行になる。
    #[test]
    fn session_inputs_match_host_inputs(mut events in prop::collection::vec((0u64..2_500, event()), 0..12), slices in prop::collection::vec(1u64..40_000, 1..4).prop_filter_map("正の長さが無い", Slices::new)) {
        events.sort_by_key(|(millis, _)| *millis);
        let at = |millis: u64| Instant::from_nanos(millis.saturating_mul(1_000_000));
        let mut fed = FakeHost::new(Behavior::default());
        for (millis, event) in &events {
            fed.add_input(at(*millis), event.clone());
        }
        let (outcome, expected) = reference(GUI, fed, quiet());
        let mut session = start(GUI, FakeHost::new(Behavior::default()), quiet(), Flow::default());
        for (millis, event) in &events {
            prop_assert_eq!(session.input(at(*millis), event.clone()), Ok(()));
        }
        let (ended, taken) = drive(session, &slices, Wait::Return);
        prop_assert_eq!(&ended.outcome, &outcome);
        prop_assert_eq!(ended.host.stdout(), expected.stdout());
        same_outputs(&taken, &expected);
    }
}

/// run_program と同じプログラム (実行ファイルと同じ所の DLL) を接続から起動しても、同じ実行で Windows 実機と同じ。
#[test]
fn a_program_with_dlls_through_a_session_matches_run_program() {
    let libraries = super::dlls::both();
    let program = Program::exe(DLL).with_libraries(&libraries);
    let mut whole = FakeHost::new(Behavior::default());
    let outcome = whole.run(program, Options::default());
    let (ended, taken) = drive(start_with(Reference, program, FakeHost::new(Behavior::default()), Options::default(), Flow::default()), &Slices::new(vec![3_000]).unwrap(), Wait::Return);
    assert_eq!(ended.outcome, outcome);
    assert_eq!(ended.outcome.end, End::Exited { code: DLL_EXIT, exception: None });
    assert_eq!(String::from_utf8_lossy(ended.host.stdout()), String::from_utf8_lossy(DLL_GOLDEN));
    same_outputs(&taken, &whole);
}

#[test]
fn the_input_scenario_through_a_session_matches_windows() {
    let (ended, _) = drive(start(INPUT, FakeHost::new(Behavior::default()), Options { code_page: CodePage::Western, ..Options::default() }, Flow::default()), &Slices::new(vec![5_000]).unwrap(), Wait::Return);
    assert_eq!(ended.outcome.end, End::Exited { code: INPUT_EXIT, exception: None });
    assert_eq!(String::from_utf8_lossy(ended.host.stdout()), String::from_utf8_lossy(INPUT_GOLDEN));
}

/// 後から書く標準入力は、書かれるまで読みを待たせ、書いた区切りのとおりに届き、閉じると終わりになる。
#[test]
fn a_session_reads_input_as_it_is_fed() {
    let guest = sake_testkit::GUESTS.iter().find(|guest| guest.name == "stdinpipe").unwrap();
    let program = Program::exe(guest.exe).with_stdin(Stdin::Fed);
    let mut session = start_with(Reference, program, FakeHost::new(Behavior::default()), Options::default(), Flow::default());
    let until_idle = |mut session: Session<FakeHost, Reference>| loop {
        match session.advance(Slice { steps: 10_000, wait: Wait::Return }) {
            Advanced::Paused(next, Pause::Budget | Pause::Backlog) => session = next,
            Advanced::Paused(next, Pause::Idle { until, host }) => {
                assert_eq!((until, host), (None, Requests::Settled));
                return Ok(next);
            }
            Advanced::Ended(ended) => return Err(Box::new(ended)),
        }
    };
    let fed = |session: Session<FakeHost, Reference>, feed: Feed<'_>| match session.stdin(feed) {
        Fed::Running(session, written) => (session, written),
        Fed::Ended(ended) => panic!("書く途中で終わった: {:?}", ended.outcome),
    };
    session = until_idle(session).unwrap();
    for piece in [b"ab".as_slice(), b"cdefg"] {
        let (next, written) = fed(session, Feed::Bytes(piece));
        assert_eq!((written, next.unread_stdin()), (Written::All, piece.len().saturating_sub(5)));
        session = until_idle(next).unwrap();
    }
    let (next, _) = fed(session, Feed::Close);
    let (next, written) = fed(next, Feed::Bytes(b"late"));
    assert_eq!(written, Written::Unread);
    let ended = until_idle(next).expect_err("閉じた後は終わる");
    assert_eq!(ended.outcome.end, End::Exited { code: guest.exit, exception: None });
    let said = String::from_utf8_lossy(ended.host.stdout()).into_owned();
    assert!(said.contains(" [ab]\r\n") && said.contains(" [cdefg]\r\n"), "{said}");
}
