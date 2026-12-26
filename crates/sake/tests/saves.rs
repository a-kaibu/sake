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
    use sake::run::{CodePage, ExeName, MachineFont, Options, Outcome, Pause, Program, Reference, Slice, Speakers, Wait};
    use sake::session::{Advanced, Ended, Flow, Started, Unopened, Unsaved};
    use sake_save::shape::Ledger;
    use sake_host_fake::{Behavior, FakeHost};
    use sake_testkit::{Guest, DSOUND, DSOUND_EXIT, DSOUND_GOLDEN, GUI, GUI_EXIT, GUI_GOLDEN, HEADLESS, HEADLESS_DATA, HEADLESS_EXIT, HEADLESS_GOLDEN, X64FLS, X64FLS_GOLDEN, X64LOCKS, X64LOCKS_GOLDEN, X64PROC, X64PROC_GOLDEN};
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

    /// `program` を `steps` 命令ごとと、どのスレッドも待っている所で保存し、記憶域だけを写した新しいホストで続ける。`steps` が `None` なら保存しない。保存した
    /// 数と、そのうち転送の途中だった数も返す。
    fn moving(program: Program<'_>, first: FakeHost, behavior: Behavior, steps: Option<u64>) -> (Seen, (usize, usize)) {
        let (mut stdout, mut stderr, mut outputs, mut saves, mut wait) = (Vec::new(), Vec::new(), Vec::new(), (0usize, 0usize), Wait::Return);
        let mut session = start(program, first);
        loop {
            match session.advance(Slice { steps: steps.unwrap_or(u64::MAX), wait }) {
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
                    // 待っている所で保存した後は、待つ出来事まで進める。
                    wait = if matches!(pause, Pause::Idle { .. }) { Wait::Sleep } else { Wait::Return };
                    if steps.is_some() && pause != Pause::Backlog {
                        if session.status().requests > 0 {
                            saves.1 = saves.1.saturating_add(1);
                        }
                        let saved = session.save().unwrap();
                        stdout.extend_from_slice(session.host().stdout());
                        stderr.extend_from_slice(session.host().stderr());
                        session = open(session.host().moved(behavior), &saved).unwrap();
                        while session.output().is_some() {}
                        saves.0 = saves.0.saturating_add(1);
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

    /// 転送に時間のかかるホスト。
    fn distant() -> Behavior {
        Behavior { latency: Duration::from_nanos(1_000_000), ..Behavior::default() }
    }

    /// 終わり方、出力、命令の数、時刻が、保存しない実行と同じ。転送に時間のかかるホストでは、転送の途中でも保存する。
    #[test]
    fn a_program_goes_on_in_another_host() {
        let slow = Behavior { step_cost: Duration::from_nanos(10), ..Behavior::default() };
        for behavior in [Behavior::default(), slow, distant()] {
            let (whole, _) = moving(Program::exe(HEADLESS), headless(behavior), behavior, None);
            assert_eq!(whole.outcome.end, End::Exited { code: HEADLESS_EXIT, exception: None });
            assert_eq!(whole.stdout, String::from_utf8_lossy(HEADLESS_GOLDEN));
            for steps in [7_919, 50_021] {
                let (moved, saves) = moving(Program::exe(HEADLESS), headless(behavior), behavior, Some(steps));
                assert!(saves.0 >= 10, "{saves:?} 回");
                assert_eq!(saves.1 > 0, behavior == distant(), "{saves:?} 回");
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
        assert!(saves.0 > 100, "{saves:?} 回");
        for (index, (moved, whole)) in moved.outputs.iter().zip(&whole.outputs).enumerate() {
            assert!(moved == whole, "{index} 番目の出力");
        }
        assert_eq!(moved, whole);
    }

    /// x64 のプログラムも、32 ビットの関数の中と、そこから呼ばれた x64 の手続きの中を含む、細かく区切った所で保存しても同じ実行になる。
    #[test]
    fn a_wide_program_goes_on_in_another_host() {
        for (exe, golden) in [(X64FLS, X64FLS_GOLDEN), (X64LOCKS, X64LOCKS_GOLDEN), (X64PROC, X64PROC_GOLDEN)] {
            let (whole, _) = moving(Program::exe(exe), FakeHost::new(Behavior::default()), Behavior::default(), None);
            assert_eq!(whole.outcome.end, End::Exited { code: EXIT, exception: None });
            assert_eq!(whole.stdout, String::from_utf8_lossy(golden));
            let (moved, saves) = moving(Program::exe(exe), FakeHost::new(Behavior::default()), Behavior::default(), Some(whole.outcome.steps / 120));
            assert!(saves.0 > 40, "{saves:?} 回");
            assert_eq!(moved, whole);
        }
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

    /// 見本にするゲスト。DLL の状態の種類ごとに一つ以上選ぶ。どれも機械のフォントを添えず、`EXIT` で終わり、途中までに書いたファイルが無くても続けられる。
    const GUESTS: &[&str] = &[
        "d3d12given", "d3d12rest",
        "headless", "gui", "iconmade", "dialog", "menu", "richedit", "clipboard", "audio", "dsound8", "wasapirender", "acmstream", "dinput8", "critsec", "fiber", "tptimer", "childproc", "pipe", "cxx", "gdibits", "gdippath", "ddflip", "d3d7light",
        "d3d9query", "d3d9cube", "d3d11state", "d3d12dev", "d2dgeom", "dwtypo", "wicstream", "olestream", "webhost", "wmi", "apcwait", "x64fls", "x64locks", "minimize", "dcclip", "timerapc", "xaudio2", "npopen", "d3d11draw", "d3d11half", "d3d11packed", "npasync", "npport", "npchild", "dxfont", "hookown", "toolmod", "procmisc", "thrlocale", "procw", "heaplock", "procmem", "gdiwidedash", "gdimeta",
    ];

    /// `GUESTS` のどれもが終わるときの終了コード。
    const EXIT: u32 = 42;

    /// 前のビルドの保存と、その続きの標準出力。
    struct Sample {
        name: &'static str,
        saved: &'static [u8],
        rest: &'static [u8],
    }

    /// `data/saves/<組>/` の見本。
    macro_rules! samples {
        ($($set:literal: $($name:literal)*;)*) => {
            &[$($(Sample {
                name: $name,
                saved: include_bytes!(concat!("data/saves/", $set, "/", $name, ".save")),
                rest: include_bytes!(concat!("data/saves/", $set, "/", $name, ".out")),
            },)*)*]
        };
    }

    /// これまでのビルドの見本。足すだけで、書き直さず、消さない (docs/save.md の「前の版の見本」)。
    const SAMPLES: &[Sample] = samples! {
        "7": "iconmade";
        "561": "d3d12given" "d3d12rest";
        "1": "headless" "gui" "dialog" "menu" "richedit" "clipboard" "audio" "dsound8" "wasapirender" "acmstream" "dinput8" "critsec" "fiber" "tptimer" "childproc" "pipe" "cxx" "gdibits" "gdippath" "ddflip" "d3d7light"
            "d3d9query" "d3d11state" "d3d12dev" "d2dgeom" "dwtypo" "wicstream" "olestream" "webhost" "wmi";
        "2": "apcwait";
        "3": "x64fls" "x64locks";
        "4": "minimize";
        "5": "headless";
        "6": "timerapc";
        "7": "d3d9cube";
        "8": "xaudio2";
        "9": "npopen";
        "572": "d3d11draw" "d3d11half" "d3d11packed";
        "611": "minimize";
        "658": "dcclip";
        "662": "npasync";
        "697": "npport";
        "713": "npchild";
        "976": "dxfont";
        "990": "dxfont";
        "1022": "dxfont";
        "1034": "hookown";
        "1086": "toolmod";
        "1134": "procmisc";
        "1149": "thrlocale";
        "1158": "procw";
        "1182": "heaplock";
        "1236": "procmem";
    };

    /// ゲスト `name` の実行ファイルとデータだけのある記憶域のホスト。
    fn stocked(guest: &Guest) -> FakeHost {
        let mut host = headless(distant());
        host.add_file(guest.file, guest.exe);
        host
    }

    fn guest(name: &str) -> &'static Guest {
        sake_testkit::GUESTS.iter().find(|guest| guest.name == name).unwrap()
    }

    fn launched(guest: &'static Guest) -> Run {
        start(Program::exe(guest.exe).named(ExeName::new(guest.file).unwrap()), stocked(guest))
    }

    /// 終わるまで進めた結果。
    fn finished(mut session: Run) -> Ended<FakeHost> {
        loop {
            while session.output().is_some() {}
            match session.advance(Slice { steps: u64::MAX, wait: Wait::Sleep }) {
                Advanced::Paused(paused, _) => session = paused,
                Advanced::Ended(ended) => return ended,
            }
        }
    }

    /// 保存 `saved` を空に近い記憶域で開くと、標準出力の続き `rest` を書いて終わる。
    fn goes_on(name: &str, saved: &[u8], rest: &[u8]) -> Result<(), String> {
        let session = open(stocked(guest(name)), saved).map_err(|error| format!("{name}: 開けない: {error:?}"))?;
        let ended = finished(session);
        if ended.outcome.end != (End::Exited { code: EXIT, exception: None }) {
            return Err(format!("{name}: 終わり方 {:?}", ended.outcome.end));
        }
        if ended.host.stdout() != rest {
            return Err(format!("{name}: 続きの出力が違う:\n{}", String::from_utf8_lossy(ended.host.stdout())));
        }
        Ok(())
    }

    /// 前のビルドの保存は、どれもこのビルドで開けて、Windows 実機と同じ続きになる。
    #[test]
    fn saves_of_earlier_builds_go_on_in_this_build() {
        let failed: Vec<String> = SAMPLES.iter().filter_map(|sample| goes_on(sample.name, sample.saved, sample.rest).err()).collect();
        assert!(failed.is_empty(), "{}", failed.join("\n"));
    }

    /// 保存する全ての型の、番号と並べ方の台帳 (docs/save.md の「型の台帳」)。
    const LEDGER: &str = include_str!("data/saves/ledger.txt");

    /// 今の型は、台帳の形の保存を全て読める。形を足したときは台帳にも足してある。合わないときは、今の形を `CARGO_TARGET_TMPDIR` の saves に置く。
    #[test]
    fn every_saved_type_keeps_its_numbers() {
        let kept: Ledger = LEDGER.parse().unwrap_or_else(|error| panic!("台帳を読めない: {error}"));
        let now = sake_windows::ledger();
        assert_eq!(now.to_string().parse(), Ok(now.clone()));
        let broken = now.cannot_read(&kept);
        assert!(broken.is_empty(), "前の保存を開けなくなる。番号を戻すか、欄を retired に移すか、absent を付ける:\n{}", broken.join("\n"));
        let added = kept.cannot_read(&now);
        let out = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("saves");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("ledger.txt"), now.to_string()).unwrap();
        assert!(added.is_empty(), "台帳に無い形がある。{} を crates/sake/tests/data/saves/ に写す:\n{}", out.join("ledger.txt").display(), added.join("\n"));
    }

    /// 前のビルドの保存は、台帳の形をしている (このビルドの保存は、見本を作る所で確かめる)。手で書いた `Save` の形が書き方と食い違えば、ここで合わない。
    #[test]
    fn saves_have_the_shape_of_the_ledger() {
        let ledger = sake_windows::ledger();
        for sample in SAMPLES {
            assert_eq!(ledger.fits("save", sample.saved), Ok(()), "{}", sample.name);
        }
    }

    /// このビルドの保存を見本と同じ所で作ると、続きを開ける。作った保存と続きの出力は、新しい見本の組にできるように
    /// `CARGO_TARGET_TMPDIR` の saves に置く。
    #[test]
    fn this_build_makes_samples() {
        let out = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("saves");
        std::fs::create_dir_all(&out).unwrap();
        let ledger = sake_windows::ledger();
        for name in GUESTS.iter().copied() {
            let guest = guest(name);
            // 半分の所の iconmade はカーソルを読み戻している。三分の一の所では、作ったアイコンが生きている。
            let part = if name == "iconmade" { 3 } else { 2 };
            let point = finished(launched(guest)).outcome.steps / part;
            let mut session = launched(guest);
            // 転送をするゲストは転送の途中で、他は命令の `point` の所で保存する。
            let transfers = name == "headless";
            while if transfers { session.status().requests == 0 } else { session.status().steps < point } {
                let slice = if transfers { Slice { steps: 100, wait: Wait::Return } } else { Slice { steps: point.saturating_sub(session.status().steps), wait: Wait::Sleep } };
                let Advanced::Paused(paused, _) = session.advance(slice) else { panic!("{name}: 保存する前に終わった") };
                session = paused;
                while session.output().is_some() {}
            }
            let saved = session.save().unwrap();
            let rest = guest.golden.unwrap().strip_prefix(session.host().stdout()).unwrap_or_else(|| panic!("{name}: 保存するまでの出力が違う"));
            assert!(!rest.is_empty(), "{name}: 続きの出力が無い");
            assert_eq!(goes_on(name, &saved, rest), Ok(()));
            assert_eq!(ledger.fits("save", &saved), Ok(()), "{name}");
            std::fs::write(out.join(format!("{name}.save")), &saved).unwrap();
            std::fs::write(out.join(format!("{name}.out")), rest).unwrap();
        }
    }
}
