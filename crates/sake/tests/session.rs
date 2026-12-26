//! 公開の接続 (sake::session)。
//!
//! - 区切り: どの長さで区切って進めても、待たずに返して呼び出し側が時計を進めても、
//!   [`run`] と同じ実行になる (終わり方、命令の数、時刻、標準出力、画面と音を混ぜた出力の順)。参照実行器でも
//!   翻訳した実行 (wasmi) でも同じ。0 命令の区切りは命令を実行せずに返す (完走の試験とは分ける)。
//! - 開始: [`sake_windows::run_program`] と同じプログラム (DLL・実行名・引数) を渡せる。
//! - 背圧: 出力が上限まで溜まると実行は進まず、取り出すと進む。入力は上限と時刻の順を拒む。
//! - 入力: 接続から渡した入力は、ホストが届けた同じ列と同じ実行になる。
//! - 停止: 止めると Cancelled で終わり、止めた時点の状態を返す。終わった実行は進められない
//!   (`advance` が `Session` を受け取る。コンパイルで落ちることは doc の試験で確かめる)。

#[cfg(test)]
#[path = "common/dlls.rs"]
mod dlls;

#[cfg(test)]
#[path = "common/gui_events.rs"]
mod gui_events;

#[cfg(test)]
mod session {
    use std::num::NonZeroUsize;

    use kome::{Duration, Instant};
    use proptest::prelude::*;
    use super::gui_events::event;
    use sake::end::End;
    use sake_host_fake::{Behavior, FakeHost, Timing};
    use sake::host::{Clock, InputEvent, Output, Transfers, Written};
    use sake::run::{CodePage, Executor, Options, Outcome, Program, Reference, Speakers, Stdin};
    use sake::run::{Pause, Requests, Slice, Wait};
    use sake::session::{Advanced, Ended, Fed, Feed, Flow, Refused, Started};
use sake_windows::{Run, Session};
    use sake_testkit::{DLL, DLL_EXIT, DLL_GOLDEN, EXIT_DURING_READ, GUI, GUI_EXIT, GUI_GOLDEN, HEADLESS, HEADLESS_DATA, HEADLESS_EXIT, HEADLESS_GOLDEN, INPUT, INPUT_EXIT, INPUT_GOLDEN};
    use sake_wasm::TargetProfile;
    use sake_wasm::dispatch::{Limits as CacheLimits, Translator};
    use sake_wasmi::Wasmi;

    /// 翻訳した実行 (wasmi)。
    fn jit() -> sake_jit::Jit<Wasmi> {
        sake_jit::Jit(Translator::new(Wasmi::new().unwrap(), TargetProfile::OPTIMIZING, CacheLimits::DEFAULT))
    }

    fn quiet() -> Options {
        Options { speakers: Speakers::None, code_page: CodePage::Western, ..Options::default() }
    }

    fn host(behavior: Behavior) -> FakeHost {
        let mut host = FakeHost::new(behavior);
        host.add_file("data.txt", HEADLESS_DATA);
        host
    }

    /// run の結果と、ホスト (受けた出力を、画面と音を混ぜて受けた順に持つ)。
    fn reference(exe: &[u8], mut host: FakeHost, options: Options) -> (Outcome, FakeHost) {
        let outcome = host.run(exe, options);
        (outcome, host)
    }

    fn start(exe: &[u8], host: FakeHost, options: Options, flow: Flow) -> Session<FakeHost, Reference> {
        start_with(Reference, exe, host, options, flow)
    }

    fn start_with<'p, X: Executor>(executor: X, program: impl Into<Program<'p>>, host: FakeHost, options: Options, flow: Flow) -> Session<FakeHost, X> {
        match Session::start(host, executor, program, options, flow) {
            Started::Running(session) => session,
            Started::Ended(ended) => panic!("起動で終わった: {:?}", ended.outcome),
        }
    }

    mod slices {
        /// 区切りの長さの列。正の長さを一つ以上含む (0 命令の区切りは何も実行しないので、0 だけでは終わらない)。
        /// 欄は見せず、作るのは [`Slices::new`] だけ。
        #[derive(Clone, Debug)]
        pub struct Slices(Vec<u64>);

        impl Slices {
            /// 正の長さが一つ以上あれば、その列。
            pub fn new(lengths: Vec<u64>) -> Option<Slices> {
                lengths.iter().any(|steps| *steps > 0).then_some(Slices(lengths))
            }

            /// `index` 番目 (列を繰り返して) の長さ。
            pub fn at(&self, index: usize) -> u64 {
                self.0.get(index.checked_rem(self.0.len()).unwrap_or(0)).copied().unwrap_or(u64::MAX)
            }
        }
    }
    use slices::Slices;

    /// `slices` の長さで順に区切って終わるまで進める。取り出した出力も返す。
    fn drive<X: Executor>(mut session: Session<FakeHost, X>, slices: &Slices, wait: Wait) -> (Ended<FakeHost>, Vec<Output>) {
        let mut taken = Vec::new();
        let mut index = 0usize;
        loop {
            index = index.wrapping_add(1);
            let steps = slices.at(index);
            session = match session.advance(Slice { steps, wait }) {
                Advanced::Ended(mut ended) => {
                    taken.append(&mut ended.outputs);
                    return (ended, taken);
                }
                Advanced::Paused(mut session, pause) => {
                    match pause {
                        // 終端の時刻の分からない要求: その終端か次の出来事の時刻まで待つ。
                        Pause::Idle { until, host: Requests::Unannounced } => session.host_mut().await_ready(until),
                        Pause::Idle { until: Some(at), host: Requests::Settled } => session.host_mut().sleep_until(at),
                        // 待つ出来事が無い: run なら Hung で終わる。
                        Pause::Idle { until: None, host: Requests::Settled } => {
                            let mut ended = session.cancel();
                            ended.outcome.end = End::Hung;
                            taken.append(&mut ended.outputs);
                            return (ended, taken);
                        }
                        Pause::Budget | Pause::Backlog => {}
                    }
                    taken.extend(std::iter::from_fn(|| session.output()));
                    session
                }
            };
        }
    }

    /// 取り出した出力が、run でホストが受けた出力と同じ列 (画面と音の間の順も含めて)。
    fn same_outputs(taken: &[Output], host: &FakeHost) {
        assert_eq!(taken, host.outputs());
    }

    /// 区切りの長さの列: 0 を含みうるが、正の長さを一つ以上含む。
    fn slicing() -> impl Strategy<Value = Slices> {
        (1u64..40_000, prop::collection::vec(0u64..40_000, 0..5), any::<prop::sample::Index>()).prop_filter_map("正の長さが無い", |(positive, mut rest, at)| {
            rest.insert(at.index(rest.len().saturating_add(1)), positive);
            Slices::new(rest)
        })
    }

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

    /// 出力が上限まで溜まると進まず、取り出すと進む。
    #[test]
    fn a_full_backlog_holds_the_guest_until_drained() {
        let flow = Flow { outputs: NonZeroUsize::MIN, ..Flow::default() };
        let mut session = start(GUI, FakeHost::new(Behavior::default()), Options { code_page: CodePage::Western, ..Options::default() }, flow);
        let mut backlogs = 0u32;
        let mut taken = Vec::new();
        let ended = loop {
            session = match session.advance(Slice { steps: u64::MAX, wait: Wait::Sleep }) {
                Advanced::Ended(ended) => break ended,
                Advanced::Paused(session, pause) => {
                    assert_eq!(pause, Pause::Backlog);
                    backlogs = backlogs.saturating_add(1);
                    let before = session.status();
                    assert_eq!(before.outputs, 1);
                    // 取り出さずに進めても、命令は一つも実行しない。
                    let Advanced::Paused(mut session, again) = session.advance(Slice { steps: u64::MAX, wait: Wait::Sleep }) else { panic!("溜まったまま終わった") };
                    assert_eq!(again, Pause::Backlog);
                    assert_eq!(session.status(), before);
                    taken.push(session.output().unwrap());
                    assert_eq!(session.output(), None);
                    session
                }
            };
        };
        assert_eq!(ended.outcome.end, End::Exited { code: GUI_EXIT, exception: None });
        taken.extend(ended.outputs);
        let (outcome, expected) = reference(GUI, FakeHost::new(Behavior::default()), Options { code_page: CodePage::Western, ..Options::default() });
        assert_eq!(ended.outcome, outcome);
        same_outputs(&taken, &expected);
        assert!(backlogs >= 2, "{backlogs}");
    }

    #[test]
    fn inputs_are_refused_when_full_or_backwards() {
        let flow = Flow { inputs: NonZeroUsize::MIN.saturating_add(1), ..Flow::default() };
        let mut session = start(GUI, FakeHost::new(Behavior::default()), quiet(), flow);
        let event = InputEvent::Move { x: 120, y: 120 };
        let late = Instant::from_nanos(3_000_000_000);
        assert_eq!(session.input(late, event.clone()), Ok(()));
        assert_eq!(session.input(Instant::from_nanos(1), event.clone()), Err(Refused::Backwards { last: late }));
        assert_eq!(session.input(late, event.clone()), Ok(()));
        assert_eq!(session.input(late, event), Err(Refused::Full));
        assert_eq!(session.status().inputs, 2);
    }

    #[test]
    fn cancelling_ends_with_the_state_so_far() {
        let session = start(HEADLESS, host(Behavior { latency: Duration::from_nanos(50_000_000), ..Behavior::default() }), Options::default(), Flow::default());
        let Advanced::Paused(session, pause) = session.advance(Slice { steps: 1, wait: Wait::Return }) else { panic!("終わった") };
        assert!(matches!(pause, Pause::Budget | Pause::Idle { .. }), "{pause:?}");
        let status = session.status();
        assert!(status.steps >= 1);
        let ended = session.cancel();
        assert_eq!(ended.outcome.end, End::Cancelled);
        assert_eq!((ended.outcome.steps, ended.outcome.time), (status.steps, status.time));
    }

    #[test]
    fn a_broken_image_ends_at_start() {
        match Session::start(FakeHost::new(Behavior::default()), Reference, &b"MZ"[..], Options::default(), Flow::default()) {
            Started::Ended(ended) => assert!(matches!(ended.outcome.end, End::BadImage(_)), "{:?}", ended.outcome),
            Started::Running(session) => panic!("動いた: {session:?}"),
        }
    }

    /// `zeros` 回の 0 命令の区切りの後に、終わるまで進める。
    fn zero_then_finish<X: Executor>(executor: X, zeros: usize) -> Result<(), TestCaseError> {
        let (outcome, expected) = reference(GUI, FakeHost::new(Behavior::default()), Options { code_page: CodePage::Western, ..Options::default() });
        let mut session = start_with(executor, GUI, FakeHost::new(Behavior::default()), Options { code_page: CodePage::Western, ..Options::default() }, Flow::default());
        let before = session.status();
        for _ in 0..zeros {
            session = match session.advance(Slice { steps: 0, wait: Wait::Return }) {
                Advanced::Paused(session, pause) => {
                    prop_assert_eq!(pause, Pause::Budget);
                    session
                }
                Advanced::Ended(ended) => return Err(TestCaseError::fail(format!("0 命令の区切りで終わった: {:?}", ended.outcome))),
            };
            prop_assert_eq!((session.status().steps, session.status().time), (before.steps, before.time));
        }
        let (ended, taken) = drive(session, &Slices::new(vec![10_000]).unwrap(), Wait::Return);
        prop_assert_eq!(&ended.outcome, &outcome);
        prop_assert_eq!(taken.as_slice(), expected.outputs());
        Ok(())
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

        /// 0 命令の区切りは、何度続けても命令を実行せず、時刻も進めずに Budget で返る。その後で正の区切りを
        /// 渡せば run と同じ実行になる。
        #[test]
        fn zero_slices_run_nothing(zeros in 1usize..16, translated in any::<bool>()) {
            if translated { zero_then_finish(jit(), zeros)? } else { zero_then_finish(Reference, zeros)? }
        }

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
}
