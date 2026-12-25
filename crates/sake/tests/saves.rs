//! 実行の全体の保存 ([`Session::save`]) を、別のホストで開いて続ける。

#[cfg(test)]
#[path = "common/machine_fonts.rs"]
mod machine_fonts;

#[cfg(test)]
mod saves {
    use std::num::NonZeroUsize;

    use kome::Duration;
    use sake::end::End;
    use sake::host::{Clock, Output, Sound, StorageError};
    use sake::run::{CodePage, MachineFont, Options, Outcome, Pause, Program, Reference, Slice, Speakers, Wait};
    use sake::session::{Advanced, Flow, Started, Unopened, Unsaved};
    use sake_host_fake::{Behavior, FakeHost};
    use sake_testkit::{DSOUND, DSOUND_EXIT, DSOUND_GOLDEN, GUI, GUI_EXIT, GUI_GOLDEN, HEADLESS, HEADLESS_DATA, HEADLESS_EXIT, HEADLESS_GOLDEN};
    use sake_windows::Session;

    use super::machine_fonts::with_machine_fonts;

    type Run = Session<FakeHost, Reference>;

    fn start(program: Program<'_>, host: FakeHost) -> Run {
        let options = Options { speakers: Speakers::Virtual, code_page: CodePage::Western, ..Options::default() };
        match Session::start(host, Reference, program, options, Flow::default()) {
            Started::Running(session) => session,
            Started::Ended(ended) => panic!("起動で終わった: {:?}", ended.outcome),
        }
    }

    fn open(host: FakeHost, saved: &[u8]) -> Result<Run, Unopened> {
        Session::open(host, Reference, saved, &[], Flow::default()).map_err(|(error, _)| error)
    }

    /// 一つの実行の、どのホストでも同じになるはずのもの。
    #[derive(Debug, PartialEq)]
    struct Seen {
        outcome: Outcome,
        stdout: String,
        stderr: String,
        outputs: Vec<Output>,
    }

    /// `program` を `steps` 命令ごとに保存し、記憶域だけを写した新しいホストで続ける。`steps` が `None` なら保存しない。保存した数も返す。
    fn moving(program: Program<'_>, first: FakeHost, behavior: Behavior, steps: Option<u64>) -> (Seen, usize) {
        let (mut stdout, mut stderr, mut outputs, mut saves) = (Vec::new(), Vec::new(), Vec::new(), 0usize);
        let mut session = start(program, first);
        loop {
            match session.advance(Slice { steps: steps.unwrap_or(u64::MAX), wait: Wait::Sleep }) {
                Advanced::Ended(ended) => {
                    outputs.extend(ended.outputs);
                    stdout.extend_from_slice(ended.host.stdout());
                    stderr.extend_from_slice(ended.host.stderr());
                    assert_eq!(ended.host.open_files(), 0, "開き直したファイルも閉じる");
                    let text = |bytes: Vec<u8>| String::from_utf8_lossy(&bytes).into_owned();
                    return (Seen { outcome: ended.outcome, stdout: text(stdout), stderr: text(stderr), outputs }, saves);
                }
                Advanced::Paused(mut paused, pause) => {
                    outputs.extend(std::iter::from_fn(|| paused.output()));
                    session = paused;
                    if pause == Pause::Budget {
                        let saved = session.save().unwrap();
                        stdout.extend_from_slice(session.host().stdout());
                        stderr.extend_from_slice(session.host().stderr());
                        session = open(session.host().moved(behavior), &saved).unwrap();
                        while session.output().is_some() {}
                        saves = saves.saturating_add(1);
                    }
                }
            }
        }
    }

    fn headless(behavior: Behavior) -> FakeHost {
        let mut host = FakeHost::new(behavior);
        host.add_file("data.txt", HEADLESS_DATA);
        host
    }

    /// 終わり方、出力、命令の数、時刻が、保存しない実行と同じ。転送の終わりに時間のかかるホストでは、転送の途中でも保存する。
    #[test]
    fn a_program_goes_on_in_another_host() {
        let slow = Behavior { step_cost: Duration::from_nanos(10), ..Behavior::default() };
        for behavior in [Behavior::default(), slow] {
            let (whole, _) = moving(Program::exe(HEADLESS), headless(behavior), behavior, None);
            assert_eq!(whole.outcome.end, End::Exited { code: HEADLESS_EXIT, exception: None });
            assert_eq!(whole.stdout, String::from_utf8_lossy(HEADLESS_GOLDEN));
            for steps in [7_919, 50_021] {
                let (moved, saves) = moving(Program::exe(HEADLESS), headless(behavior), behavior, Some(steps));
                assert!(saves >= 10, "{saves} 回");
                assert_eq!(moved, whole, "{steps} 命令ごと");
            }
        }
    }

    /// ウィンドウの手続きの中を含む、数百命令ごとの全ての所で保存しても、画面と音まで同じ実行になる。
    #[test]
    fn a_window_procedure_goes_on_in_another_host() {
        let (whole, _) = moving(Program::exe(GUI), FakeHost::new(Behavior::default()), Behavior::default(), None);
        assert_eq!(whole.outcome.end, End::Exited { code: GUI_EXIT, exception: None });
        assert_eq!(whole.stdout, String::from_utf8_lossy(GUI_GOLDEN));
        let steps = whole.outcome.steps / 200;
        let (moved, saves) = moving(Program::exe(GUI), FakeHost::new(Behavior::default()), Behavior::default(), Some(steps));
        assert!(saves > 100, "{saves} 回");
        for (index, (moved, whole)) in moved.outputs.iter().zip(&whole.outputs).enumerate() {
            assert!(moved == whole, "{index} 番目の出力");
        }
        assert_eq!(moved, whole);
    }

    /// `ready` になる所まで進めて、そこまでの出力とともに返す。
    fn until(mut session: Run, steps: u64, ready: impl Fn(&[Output]) -> bool) -> (Run, Vec<Output>) {
        let mut outputs = Vec::new();
        while !ready(&outputs) {
            match session.advance(Slice { steps, wait: Wait::Sleep }) {
                Advanced::Paused(paused, _) => session = paused,
                Advanced::Ended(ended) => panic!("待つ所より前に終わった: {:?}", ended.outcome),
            }
            outputs.extend(std::iter::from_fn(|| session.output()));
        }
        (session, outputs)
    }

    /// 空の記憶域の新しいホストで開いて、初めの出力とともに返す。
    fn elsewhere(mut session: Run) -> (Run, Vec<Output>) {
        let mut opened = open(FakeHost::new(Behavior::default()), &session.save().unwrap()).unwrap();
        let outputs = std::iter::from_fn(|| opened.output()).collect();
        (opened, outputs)
    }

    /// 開いたホストの初めの出力は、最後に見せた画面と、開いている音の流れ。
    #[test]
    fn the_screen_and_the_sounds_come_back() {
        let framed = |outputs: &[Output]| outputs.iter().rev().find_map(|output| if let Output::Frame(frame) = output { Some(frame.clone()) } else { None });
        let (session, seen) = until(start(Program::exe(GUI), FakeHost::new(Behavior::default())), 1_000, |seen| framed(seen).is_some());
        let (_, again) = elsewhere(session);
        let (last, shown) = (framed(&seen).unwrap(), framed(&again).unwrap());
        assert_eq!((shown.window, shown.left, shown.top, shown.width, shown.height, shown.shown), (last.window, last.left, last.top, last.width, last.height, last.shown));

        let opens = |outputs: &[Output]| outputs.iter().find(|output| matches!(output, Output::Sound(Sound::Open { .. }))).cloned();
        let (session, seen) = until(start(Program::exe(DSOUND), FakeHost::new(Behavior::default())), 100, |seen| opens(seen).is_some());
        let (opened, again) = elsewhere(session);
        assert_eq!(opens(&again), opens(&seen));
        let Advanced::Ended(ended) = opened.advance(Slice { steps: u64::MAX, wait: Wait::Sleep }) else { panic!("出力の上限に届かない") };
        assert_eq!(ended.outcome.end, End::Exited { code: DSOUND_EXIT, exception: None });
        assert!(String::from_utf8_lossy(DSOUND_GOLDEN).ends_with(&*String::from_utf8_lossy(ended.host.stdout())));
    }

    #[test]
    fn waiting_outputs_are_taken_first() {
        let flow = Flow { outputs: NonZeroUsize::MIN, ..Flow::default() };
        let Started::Running(session) = Session::<FakeHost, Reference>::start(FakeHost::new(Behavior::default()), Reference, Program::exe(GUI), Options { code_page: CodePage::Western, ..Options::default() }, flow) else { panic!("起動で終わった") };
        let Advanced::Paused(mut session, Pause::Backlog) = session.advance(Slice { steps: u64::MAX, wait: Wait::Sleep }) else { panic!("出力が溜まらない") };
        assert_eq!(session.save(), Err(Unsaved::Outputs));
        while session.output().is_some() {}
        assert!(session.save().is_ok());
    }

    #[test]
    fn a_missing_file_or_font_refuses_the_save() {
        // ファイルを開いている間に保存する。
        let mut session = start(Program::exe(HEADLESS), headless(Behavior::default()));
        while session.host().open_files() == 0 {
            session = match session.advance(Slice { steps: 100, wait: Wait::Sleep }) {
                Advanced::Paused(paused, _) => paused,
                Advanced::Ended(ended) => panic!("開かずに終わった: {:?}", ended.outcome),
            };
        }
        let saved = session.save().unwrap();
        let refused = open(FakeHost::new(Behavior::default()), &saved);
        assert!(matches!(refused, Err(Unopened::File(_, StorageError::NotFound))), "{refused:?}");
        let cut = saved.get(..saved.len() / 2).unwrap();
        assert!(matches!(open(headless(Behavior::default()), cut), Err(Unopened::State(_))));
        assert!(open(headless(Behavior::default()), &saved).is_ok());

        with_machine_fonts(|fonts| {
            let program = Program { fonts, ..Program::exe(HEADLESS) };
            let saved = start(program, headless(Behavior::default())).save().unwrap();
            let refused = open(headless(Behavior::default()), &saved);
            assert!(matches!(refused, Err(Unopened::Font(_))), "{refused:?}");
            // 名前が同じでも、中身の違うフォントでは開かない。
            let outlines: Vec<MachineFont<'_>> = fonts.iter().filter(|font| !font.name.to_ascii_lowercase().ends_with(".fon")).copied().collect();
            let swapped: Vec<MachineFont<'_>> = outlines.iter().zip(outlines.iter().cycle().skip(1)).map(|(font, other)| MachineFont { name: font.name, bytes: other.bytes }).collect();
            let refused = Run::open(headless(Behavior::default()), Reference, &saved, &swapped, Flow::default()).map_err(|(error, _)| error);
            assert!(matches!(refused, Err(Unopened::Font(_))), "{refused:?}");
            assert!(Run::open(headless(Behavior::default()), Reference, &saved, fonts, Flow::default()).is_ok());
            Ok(())
        })
        .unwrap();
    }

    /// 開いた実行の時計は、保存した時刻から進む。
    #[test]
    fn the_clock_goes_on_from_the_saved_time() {
        let behavior = Behavior { step_cost: Duration::from_nanos(100), ..Behavior::default() };
        let Advanced::Paused(mut session, _) = start(Program::exe(HEADLESS), headless(behavior)).advance(Slice { steps: 10_000, wait: Wait::Sleep }) else { panic!("途中で終わった") };
        let now = session.host_mut().now();
        let saved = session.save().unwrap();
        assert_eq!(open(headless(behavior), &saved).unwrap().host_mut().now(), now);
    }
}
