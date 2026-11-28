//! 公開の接続 (sake::session)。
//!
//! - 区切り: どの長さで区切って進めても、待たずに返して呼び出し側が時計を進めても、
//!   [`run`] と同じ実行になる (終わり方、命令の数、時刻、標準出力、画面と音)。
//! - 背圧: 出力が上限まで溜まると実行は進まず、取り出すと進む。入力は上限と時刻の順を拒む。
//! - 入力: 接続から渡した入力は、ホストが届けた同じ列と同じ実行になる。
//! - 停止: 止めると Cancelled で終わり、止めた時点の状態を返す。終わった実行は進められない
//!   (`advance` が `Session` を受け取る。コンパイルで落ちることは doc の試験で確かめる)。


#[cfg(test)]
mod session {
    use std::num::NonZeroUsize;

    use kome::{Duration, Instant};
    use proptest::prelude::*;
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::host::{Button, Clock, InputEvent, Output, Scan, Vk};
    use sake::run::{Options, Outcome, Reference, Speakers, run};
    use sake::session::{Advanced, Ended, Flow, Pause, Refused, Session, Slice, Started, Wait};
    use sake_testkit::{GUI, GUI_EXIT, GUI_GOLDEN, HEADLESS, HEADLESS_DATA, HEADLESS_EXIT, HEADLESS_GOLDEN, INPUT, INPUT_EXIT, INPUT_GOLDEN};

    fn quiet() -> Options {
        Options { speakers: Speakers::None, ..Options::default() }
    }

    fn host(behavior: Behavior) -> FakeHost {
        let mut host = FakeHost::new(behavior);
        host.add_file("data.txt", HEADLESS_DATA);
        host
    }

    /// run の結果と、ホストへ渡した出力 (画面と音を出た順ではなく種類ごとに)。
    fn reference(exe: &[u8], mut host: FakeHost, options: Options) -> (Outcome, FakeHost) {
        let outcome = run(&mut host, exe, options);
        (outcome, host)
    }

    fn start(exe: &[u8], host: FakeHost, options: Options, flow: Flow) -> Session<FakeHost, Reference> {
        match Session::start(host, Reference, exe, options, flow) {
            Started::Running(session) => session,
            Started::Ended(ended) => panic!("起動で終わった: {:?}", ended.outcome),
        }
    }

    /// `slices` の長さで順に区切って終わるまで進める。取り出した出力も返す。
    fn drive(mut session: Session<FakeHost, Reference>, slices: &[u64], wait: Wait) -> (Ended<FakeHost>, Vec<Output>) {
        let mut taken = Vec::new();
        let mut index = 0usize;
        loop {
            index = index.wrapping_add(1);
            let steps = slices.get(index.checked_rem(slices.len()).unwrap_or(0)).copied().unwrap_or(u64::MAX);
            session = match session.advance(Slice { steps, wait }) {
                Advanced::Ended(mut ended) => {
                    taken.append(&mut ended.outputs);
                    return (ended, taken);
                }
                Advanced::Paused(mut session, pause) => {
                    match pause {
                        Pause::Idle { until: Some(at) } => session.host_mut().sleep_until(at),
                        // 待つ出来事が無い: run なら Hung で終わる。
                        Pause::Idle { until: None } => {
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

    fn same_outputs(taken: &[Output], host: &FakeHost) {
        let frames: Vec<_> = taken.iter().filter_map(|output| if let Output::Frame(frame) = output { Some(frame.clone()) } else { None }).collect();
        let sounds: Vec<_> = taken.iter().filter_map(|output| if let Output::Sound(sound) = output { Some(sound.clone()) } else { None }).collect();
        assert_eq!(frames, host.frames());
        assert_eq!(sounds, host.sounds());
    }

    #[test]
    fn the_headless_scenario_through_a_session_matches_windows() {
        let session = start(HEADLESS, host(Behavior::default()), Options::default(), Flow::default());
        let (ended, taken) = drive(session, &[u64::MAX], Wait::Sleep);
        assert_eq!(ended.outcome.end, End::Exited { code: HEADLESS_EXIT, exception: None });
        assert_eq!(String::from_utf8_lossy(ended.host.stdout()), String::from_utf8_lossy(HEADLESS_GOLDEN));
        assert!(taken.is_empty());
    }

    #[test]
    fn the_gui_scenario_through_a_session_matches_windows() {
        let session = start(GUI, FakeHost::new(Behavior::default()), Options::default(), Flow::default());
        let (ended, taken) = drive(session, &[10_000], Wait::Return);
        assert_eq!(ended.outcome.end, End::Exited { code: GUI_EXIT, exception: None });
        assert_eq!(String::from_utf8_lossy(ended.host.stdout()), String::from_utf8_lossy(GUI_GOLDEN));
        // 出力は接続が持ち、ホストへは渡さない。
        assert!(ended.host.frames().is_empty());
        let (_, expected) = reference(GUI, FakeHost::new(Behavior::default()), Options::default());
        same_outputs(&taken, &expected);
    }

    /// 出力が上限まで溜まると進まず、取り出すと進む。
    #[test]
    fn a_full_backlog_holds_the_guest_until_drained() {
        let flow = Flow { outputs: NonZeroUsize::MIN, ..Flow::default() };
        let mut session = start(GUI, FakeHost::new(Behavior::default()), Options::default(), flow);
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
        let (outcome, expected) = reference(GUI, FakeHost::new(Behavior::default()), Options::default());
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
        match Session::start(FakeHost::new(Behavior::default()), Reference, b"MZ", Options::default(), Flow::default()) {
            Started::Ended(ended) => assert!(matches!(ended.outcome.end, End::BadImage(_)), "{:?}", ended.outcome),
            Started::Running(session) => panic!("動いた: {session:?}"),
        }
    }

    fn event() -> impl Strategy<Value = InputEvent> {
        let button = prop_oneof![Just(Button::Left), Just(Button::Right)];
        prop_oneof![
            (100i32..260, 100i32..220).prop_map(|(x, y)| InputEvent::Move { x, y }),
            (button, any::<bool>()).prop_map(|(button, down)| InputEvent::Button { button, down }),
            (prop_oneof![Just(b'G'), Just(b'A'), Just(b'S')], any::<bool>()).prop_map(|(vk, down)| InputEvent::Key { vk: Vk(vk), scan: Scan { code: 0x22, extended: false }, down }),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 12, ..ProptestConfig::default() })]

        /// どう区切っても、待たずに返しても、run と同じ実行。
        #[test]
        fn any_slicing_runs_the_same(slices in prop::collection::vec(0u64..40_000, 1..6), wait in prop_oneof![Just(Wait::Sleep), Just(Wait::Return)], latency in 0u64..20_000_000) {
            let behavior = Behavior { latency: Duration::from_nanos(latency), ..Behavior::default() };
            for (exe, options) in [(HEADLESS, Options::default()), (GUI, Options::default()), (INPUT, Options::default())] {
                let (outcome, expected) = reference(exe, host(behavior), options);
                let (ended, taken) = drive(start(exe, host(behavior), options, Flow::default()), &slices, wait);
                prop_assert_eq!(&ended.outcome, &outcome);
                prop_assert_eq!(ended.host.stdout(), expected.stdout());
                same_outputs(&taken, &expected);
            }
        }

        /// 接続から渡した入力は、ホストが同じ時刻に届けた入力と同じ実行になる。
        #[test]
        fn session_inputs_match_host_inputs(mut events in prop::collection::vec((0u64..2_500, event()), 0..12), slices in prop::collection::vec(1u64..40_000, 1..4)) {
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

    #[test]
    fn the_input_scenario_through_a_session_matches_windows() {
        let (ended, _) = drive(start(INPUT, FakeHost::new(Behavior::default()), Options::default(), Flow::default()), &[5_000], Wait::Return);
        assert_eq!(ended.outcome.end, End::Exited { code: INPUT_EXIT, exception: None });
        assert_eq!(String::from_utf8_lossy(ended.host.stdout()), String::from_utf8_lossy(INPUT_GOLDEN));
    }
}
