//! `guest/mac` の Objective-C を clang と ld64.lld で実行ファイルにし、自前の libobjc で終わりまで動かす。
//!
//! 実行ファイルはリポジトリに置かない。道具が無ければ失敗する (`SAKE_LLVM_BIN` で道具の場所を指せる)。

#[cfg(test)]
mod common;
#[cfg(test)]
#[path = "common/runs.rs"]
mod runs;

#[cfg(test)]
mod messaging {
    use sake_core::host::Clock as _;
    use std::path::{Path, PathBuf};

    use sake_core::exec::{Reference, WideExecutor};
    use sake_files::Files;
    use sake_files::store::InMemory;
    use sake_guestmem::region::VecRegion;
    use sake_host_fake::{Behavior, FakeHost};
    use sake_mac::end::{End, Messaging, Signal, Unsupported};
    use sake_mac::input::Whole;
    use sake_mac::run::{self, Cpu, Options, Process, Progress, Spaces};
    use sake_mac::stack::Contents;
    use sake_scene::Selector;

    use crate::common::hex;
    use crate::runs;

    /// `guest/mac/NAME.m` を x86-64 の macOS の実行ファイルにする。
    fn build(name: &str, arc: bool) -> Vec<u8> {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../guest/mac");
        let made = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("messaging");
        sake_guestbuild::mac::objc(&source, &made, name, arc).unwrap()
    }

    fn execute(name: &str, arc: bool) -> (End, String) {
        let (end, out) = runs::execute(&build(name, arc), b"/private/tmp/a", &[b"a"], &[]);
        (end, hex(&out))
    }

    /// 画面を操作しながら動かすアプリ。
    struct Agent {
        host: FakeHost,
        spaces: Spaces<VecRegion>,
        process: Process,
        files: Files<InMemory>,
    }

    impl Agent {
        fn start(file: &[u8]) -> Self {
            let mut host = FakeHost::new(Behavior::default());
            let mut files = crate::common::files();
            let mut spaces = run::spaces(&mut host, WideExecutor::<Cpu>::start(&mut Reference), Options::default().limits).unwrap();
            let contents = Contents { path: b"/private/tmp/a", arguments: &[b"a"], environment: &[] };
            let mut process = Process::load(&mut spaces, &mut files, file, contents, Options::default()).unwrap();
            process.interact();
            Self { host, spaces, process, files }
        }

        /// 操作を待つか終わるまで進める。
        fn wait(&mut self) -> Progress {
            for _ in 0..10_000 {
                let progress = self.process.step(&mut self.spaces, &mut self.host, &mut Whole(b""), &mut Reference, &mut self.files, Options::default());
                match progress {
                    Ok(Progress::Ran) => {}
                    Ok(progress @ (Progress::Waiting | Progress::Over(_))) => return progress,
                    Err(end) => return Progress::Over(end),
                }
            }
            Progress::Ran
        }

        fn press(&mut self, selector: &Selector) {
            let id = self.process.scene().find(selector).map(|element| element.id).unwrap();
            self.process.press(id.0).unwrap();
        }
    }

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    /// 本物の macOS で同じ源を動かした終わり方と、パイプに出たもの (`guest/mac/golden/`、kikizake の `mac/objc/golden/` の写し)。
    fn recorded(name: &str) -> (End, String) {
        let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../guest/mac/golden");
        let status = std::fs::read_to_string(golden.join(format!("{name}.exit"))).unwrap();
        // (134 はシェルが SIGABRT (6) に付ける 128 + 6)
        let end = match status.trim().parse().unwrap() {
            134_u8 => End::Signaled(Signal::Abort),
            code => End::Exited(code),
        };
        (end, hex(&std::fs::read(golden.join(format!("{name}.stdout"))).unwrap()))
    }

    /// メッセージ・継承・super・カテゴリ・nil・参照の数・自動解放の入れ子。
    #[test]
    fn messages_run_as_the_methods_say() {
        assert_eq!(execute("objc", false), recorded("objc"));
    }

    /// ARC: 戻り値は自動解放せずに手渡され、書き換えた強い参照はその場で、残りは `.cxx_destruct` で手放される。
    #[test]
    fn strong_references_are_released() {
        assert_eq!(execute("arc", true), recorded("arc"));
    }

    /// クラスに無いセレクタは SIGABRT で終わり、パイプの stdout に溜めた分は書かれない。
    #[test]
    fn an_unknown_selector_aborts() {
        assert_eq!(execute("unknown", false), recorded("unknown"));
    }

    /// 記録の `strings.stdout` のうち、`text.m` の書く名前の行 (掃引と `initWithCharacters:` の行を除く)。
    #[test]
    fn strings_answer_as_on_macos() {
        let names = ["ascii", "upper", "lower", "empty", "wide", "wide-upper", "wide-lower", "sigma", "nul", "utf8", "bad-utf8", "append", "equal"];
        let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../guest/mac/golden/strings.stdout");
        let recorded = std::fs::read(golden).unwrap();
        // (出力は行の順で、`sigma-番号` の行は `sigma` の行の後、`nul` の行の前に並ぶ)
        let expected: Vec<&[u8]> = recorded
            .split_inclusive(|byte| *byte == b'\n')
            .filter(|line| {
                let name = line.split(|byte| *byte == b' ').next().unwrap_or_default();
                name.starts_with(b"sigma-") || names.iter().any(|known| known.as_bytes() == name)
            })
            .collect();
        assert_eq!(execute("text", false), (End::Exited(0), hex(&expected.concat())));
    }

    /// デリゲートへの知らせの順番と、`terminate:` で終わって `run` から戻らないこと。
    #[test]
    fn an_application_launches_and_terminates_as_on_macos() {
        assert_eq!(execute("launch", false), recorded("launch"));
    }

    /// 窓・欄・ラベル・ボタンの初めの値と、押したときの動作、最後の窓を閉じたときの終わり方。
    #[test]
    fn a_window_with_a_button_answers_as_on_macos() {
        assert_eq!(execute("appkit", false), recorded("appkit"));
    }

    /// 欄の打てる・選べるの切り替えと、ボタンを押すたびに入れ替わる値。
    #[test]
    fn setters_and_clicks_answer_as_on_macos() {
        assert_eq!(execute("toggles", false), recorded("toggles"));
    }

    /// コードで窓を作るアプリ: 窓のサブクラス、部品の設定、`stringWithFormat:`、閉じてよいかの問い。
    #[test]
    fn a_window_written_in_code_answers_as_on_macos() {
        assert_eq!(execute("applications", false), recorded("applications"));
    }

    /// `stringWithFormat:` の C の指定、`%@`、ASCII の外の文字。
    #[test]
    fn strings_are_formatted_as_on_macos() {
        assert_eq!(execute("format", false), recorded("format"));
    }

    /// ボタンの種類と混在ごとの、`setState:` と押した後の状態。
    #[test]
    fn button_states_move_as_on_macos() {
        assert_eq!(execute("state", false), recorded("state"));
    }

    /// フォントの名前と特徴の変換、色の成分、範囲に入れずに持つ `NSLevelIndicator` の値は、macOS と同じ。
    #[test]
    fn fonts_colors_and_levels_answer_as_on_macos() {
        for (program, record) in [("fonts", "fonts"), ("arial", "appkit-arial"), ("level", "appkit-level")] {
            assert_eq!(execute(program, false), recorded(record), "{program}");
        }
    }

    /// ラジオボタンは、同じ上の部品の下の同じ動作の組で、印が付くとほかが消える。
    #[test]
    fn radio_groups_move_as_on_macos() {
        assert_eq!(execute("radio", false), recorded("radio"));
    }

    /// スイッチの状態は、macOS の記録の初めの部分と同じ。
    #[test]
    fn a_switch_keeps_state_as_on_macos() {
        let (end, out) = execute("switch", false);
        let (_, record) = recorded("appkit-switch");
        assert_eq!(end, End::Exited(0));
        assert!(record.starts_with(&out) && out.len() > 200, "{out}");
    }

    /// 下の部品を持つ部品の解放は、名前を付けて止まる。
    #[test]
    fn a_view_with_subviews_is_not_deallocated() {
        assert_eq!(execute("nested", false), (End::Unsupported(Unsupported::Messaging(Messaging::Receiver)), hex(&[])));
    }

    /// `makeFirstResponder:` で入力先にした欄は、全体が選ばれていて、打つと置き換わる (`guest/mac/golden/appkit-focus.stdout`)。
    #[test]
    fn typing_replaces_the_first_responder() {
        let mut agent = Agent::start(&build("focus", false));
        assert_eq!(agent.wait(), Progress::Waiting);
        assert_eq!(agent.process.type_text(&units("ab")), Ok(()));
        let tree = agent.process.scene().to_string();
        assert!(tree.contains("textBox1") && !tree.contains("textBox2") && tree.contains("ab"), "{tree}");
        assert_eq!(agent.host.stdout(), b"made 1\n");
    }

    /// スライダーと進み具合の棒の値は、macOS の記録の行を順に抜いたもの。
    #[test]
    fn ranges_keep_values_as_on_macos() {
        let (end, out) = runs::execute(&build("slider", false), b"/private/tmp/a", &[b"a"], &[]);
        assert_eq!(end, End::Exited(0));
        let out = String::from_utf8(out).unwrap();
        let record = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../guest/mac/golden/appkit-slider.stdout")).unwrap();
        let mut rest = record.lines();
        for line in out.lines() {
            assert!(rest.any(|known| known == line), "macOS の記録に無いか順が違う行: {line}");
        }
        assert!(out.lines().count() > 80, "{out}");
    }

    /// `NSTimer` の鳴る順と持ち物は、macOS の記録から鳴った時刻を除いたものと同じ。
    #[test]
    fn timers_ring_as_on_macos() {
        let (end, out) = runs::execute(&build("timer", false), b"/private/tmp/a", &[b"a"], &[]);
        assert_eq!(end, End::Exited(0));
        let record = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../guest/mac/golden/appkit-timer.stdout")).unwrap();
        let timeless = |line: &str| match line.split_once(" at ") {
            Some((head, tail)) => format!("{head}{}\n", tail.trim_start_matches(|letter: char| letter.is_ascii_digit())),
            None => format!("{line}\n"),
        };
        let expected: String = record.lines().map(timeless).collect();
        assert_eq!(String::from_utf8(out).unwrap(), expected);
    }

    /// 画面を操作する呼ぶ側には、次にタイマーが鳴る時が分かり、その時まで進めると鳴る。
    #[test]
    fn a_timer_rings_when_its_time_comes() {
        let mut agent = Agent::start(&build("tick", false));
        assert_eq!(agent.wait(), Progress::Waiting);
        for count in 1..=3 {
            let at = agent.process.deadline().unwrap();
            agent.host.sleep_until(at);
            assert_eq!(agent.wait(), Progress::Waiting);
            assert!(agent.host.stdout().ends_with(format!("tick {count}\n").as_bytes()));
        }
        assert_eq!(agent.process.deadline(), None);
    }

    /// 相手の無い動作は、窓、アプリのデリゲートの順に受けるものを探し、無ければ何も起きない。
    #[test]
    fn actions_without_a_target_travel_the_responder_chain() {
        let mut agent = Agent::start(&build("chain", false));
        assert_eq!(agent.wait(), Progress::Waiting);
        for (title, told) in [("button \"Lonely\"", &b""[..]), ("button \"Press\"", b"delegate: pressed\n")] {
            agent.press(&title.parse::<Selector>().unwrap());
            assert_eq!(agent.wait(), Progress::Waiting);
            assert_eq!(agent.host.stdout(), told);
        }
        let slider = agent.process.scene().find(&"slider \"\"".parse::<Selector>().unwrap()).map(|element| element.id.0).unwrap();
        assert_eq!(agent.process.set_value(slider, &units("0.25")), Ok(()));
        assert_eq!(agent.wait(), Progress::Waiting);
        assert_eq!(agent.host.stdout(), b"delegate: pressed\nwindow: moved to 0.25\n");
    }

    /// 画面を操作する呼ぶ側は、欄に打って、ボタンを名指しで押して、結果を画面の木で読む。
    #[test]
    fn an_agent_types_and_presses() {
        let mut agent = Agent::start(&build("upper", false));
        assert_eq!(agent.wait(), Progress::Waiting);
        let button = |title: &str| format!("button \"{title}\"").parse::<Selector>().unwrap();
        assert_eq!(agent.process.type_text(&units("hello")), Ok(()));
        agent.press(&button("Convert"));
        assert_eq!(agent.wait(), Progress::Waiting);
        let tree = agent.process.scene().to_string();
        assert!(tree.contains("HELLO") && tree.contains("Upper"), "{tree}");
        agent.press(&button("Quit"));
        assert_eq!(agent.wait(), Progress::Over(End::Exited(0)));
        assert_eq!(agent.host.stdout(), b"window made 8\nconverted [HELLO]\n");
    }

    /// `NSAlert` のシートが出ている間は裏の窓を押せず、シートのボタンを押すとブロックに答えが届いてシートが消える。
    #[test]
    fn a_sheet_answers_its_block() {
        let mut agent = Agent::start(&build("alert", false));
        assert_eq!(agent.wait(), Progress::Waiting);
        let button = |title: &str| format!("button \"{title}\"").parse::<Selector>().unwrap();
        let mut told = String::new();
        for (asks, answer, says) in [("Ask", "Cancel", "alert [Message] [Hello, World!] style 2\nshown\nanswered 1001\n"), ("Ask", "OK", "alert [Message] [Hello, World!] style 2\nshown\nanswered 1000\n"), ("Ask plain", "OK", "answered 0\n"), ("Ask silently", "OK", "")] {
            agent.press(&button(asks));
            assert_eq!(agent.wait(), Progress::Waiting);
            let tree = agent.process.scene().to_string();
            assert!(tree.contains("dialog \"alert\""), "{tree}");
            let behind = agent.process.scene().find(&button("Ask")).map(|element| element.id.0).unwrap();
            assert!(agent.process.press(behind).is_err());
            agent.press(&button(answer));
            assert_eq!(agent.wait(), Progress::Waiting);
            let tree = agent.process.scene().to_string();
            assert!(!tree.contains("dialog"), "{tree}");
            told.push_str(says);
            assert_eq!(String::from_utf8_lossy(agent.host.stdout()), told);
        }
    }

    /// 起動の後に送るものの無い `run` は、名前を付けて止まる。
    #[test]
    fn an_application_waiting_for_events_stops() {
        assert_eq!(execute("waiting", false), (End::Unsupported(Unsupported::Messaging(Messaging::Events)), hex(&[])));
    }

    /// 文字列の外の番号は、名前を付けて止まる。
    #[test]
    fn text_outside_a_string_stops() {
        assert_eq!(execute("outside", false), (End::Unsupported(Unsupported::Messaging(Messaging::Argument)), hex(&[])));
    }
}
