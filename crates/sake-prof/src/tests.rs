//! 引数の試験。

use std::path::PathBuf;

use sake_report::report::Weight;

use crate::cli::{Command, DEFAULT_ARGS_LIMIT, DEFAULT_EVERY, Device, Engine, Measure, parse};

#[test]
fn the_command_line_is_read_and_refused_with_reasons() {
    let args = |text: &str| text.split(' ').map(str::to_owned).collect::<Vec<_>>();
    let measure = |out: &str, engine, every, args: Option<&str>, args_limit| Measure { out: PathBuf::from(out), engine, every, args: args.map(str::to_owned), args_limit, fonts: None };
    let every = core::num::NonZeroU64::new(DEFAULT_EVERY);
    assert_eq!(
        parse(args("run game.exe")),
        Ok(Command::Run { exe: PathBuf::from("game.exe"), measure: measure("sake.sakeprof", Engine::Optimizing, every, None, DEFAULT_ARGS_LIMIT), root: None, steps: None, code_page: None, screen: None, device: Device::Absent, record: None, clock: crate::cli::HostClock::Real })
    );
    assert_eq!(
        parse(args("run game.exe -o a.sakeprof --engine reference --no-guest --root r --steps 9 --codepage 1252 --screen 1280x720 --bench --record t.trace --virtual-clock --args kernel32!Create*,user32!* --args-limit 3")),
        Ok(Command::Run {
            exe: PathBuf::from("game.exe"),
            measure: measure("a.sakeprof", Engine::Reference, None, Some("kernel32!Create*,user32!*"), 3),
            root: Some(PathBuf::from("r")),
            steps: Some(9),
            code_page: Some(sake::run::CodePage::Western),
            screen: Some(sake::run::Screen::Hd),
            device: Device::Bench,
            record: Some(PathBuf::from("t.trace")),
            clock: crate::cli::HostClock::Virtual,
        })
    );
    assert_eq!(
        parse(args("replay game.exe t.trace --engine baseline --every 5")),
        Ok(Command::Replay { exe: PathBuf::from("game.exe"), trace: PathBuf::from("t.trace"), measure: measure("sake.sakeprof", Engine::Baseline, core::num::NonZeroU64::new(5), None, DEFAULT_ARGS_LIMIT), cross: false })
    );
    let fonted = Measure { fonts: Some(PathBuf::from("f")), ..measure("sake.sakeprof", Engine::Optimizing, every, None, DEFAULT_ARGS_LIMIT) };
    assert_eq!(parse(args("replay game.exe t.trace --fonts f")), Ok(Command::Replay { exe: PathBuf::from("game.exe"), trace: PathBuf::from("t.trace"), measure: fonted.clone(), cross: false }));
    assert_eq!(
        parse(args("run game.exe --fonts f")),
        Ok(Command::Run { exe: PathBuf::from("game.exe"), measure: fonted, root: None, steps: None, code_page: None, screen: None, device: Device::Absent, record: None, clock: crate::cli::HostClock::Real })
    );
    assert!(matches!(parse(args("run game.exe --input a.txt")), Ok(Command::Run { device: Device::Script(script), .. }) if script.as_path() == std::path::Path::new("a.txt")));
    assert!(parse(args("run game.exe --bench --input a.txt")).unwrap_err().contains("--input"));
    assert!(parse(args("top a --fonts f")).unwrap_err().contains("--fonts"));
    assert!(parse(args("run game.exe --fonts")).unwrap_err().contains("--fonts の値"));
    assert_eq!(
        parse(args("replay game.exe t.trace --cross")),
        Ok(Command::Replay { exe: PathBuf::from("game.exe"), trace: PathBuf::from("t.trace"), measure: measure("sake.sakeprof", Engine::Optimizing, core::num::NonZeroU64::new(crate::cli::DEFAULT_EVERY), None, DEFAULT_ARGS_LIMIT), cross: true })
    );
    assert_eq!(parse(args("report a.sakeprof --title t")), Ok(Command::Report { profile: PathBuf::from("a.sakeprof"), out: PathBuf::from("a.report.html"), title: Some("t".to_owned()) }));
    assert_eq!(parse(args("summary a")), Ok(Command::Summary { profile: PathBuf::from("a") }));
    assert_eq!(parse(args("triage a")), Ok(Command::Triage { profile: PathBuf::from("a"), rows: crate::cli::DEFAULT_TRIAGE_ROWS }));
    assert_eq!(parse(args("triage a -n 3")), Ok(Command::Triage { profile: PathBuf::from("a"), rows: 3 }));
    assert_eq!(parse(args("fetch 体験 --list --refresh --cache c")), Ok(Command::Fetch { query: "体験".to_owned(), list: true, refresh: true, cache: Some(PathBuf::from("c")) }));
    assert_eq!(parse(args("top a --by steps --kind API -n 5")), Ok(Command::Top { profile: PathBuf::from("a"), by: Weight::Steps, kind: Some("API".to_owned()), rows: 5 }));
    assert_eq!(parse(args("flame a.sakeprof")), Ok(Command::Flame { profile: PathBuf::from("a.sakeprof"), out: PathBuf::from("a.html"), title: None }));
    assert_eq!(parse(args("diff a b")), Ok(Command::Diff { base: PathBuf::from("a"), new: PathBuf::from("b"), by: Weight::Time, rows: 30 }));
    assert_eq!(parse(args("folded a --by bytes")), Ok(Command::Folded { profile: PathBuf::from("a"), by: Weight::Bytes }));
    for (bad, why) in [
        ("", "知らないコマンド: "),
        ("run", "実行ファイルがありません"),
        ("run a --every 0", "--every の値 0"),
        ("run a --every 5 --no-guest", "一緒に使えない"),
        ("run a --engine v8", "--engine の値 v8"),
        ("top a --kind cpu", "--kind の値 cpu"),
        ("top a --by cpu", "--by の値 cpu"),
        ("top a -o x", "top では -o を使えない"),
        ("diff a", "新の記録がありません"),
        ("folded a b", "余分な引数: b"),
        ("top a --what", "知らない選択肢: --what"),
        ("top a -n", "-n の値がありません"),
        ("pprof a", "知らないコマンド: pprof"),
        ("run a --args-limit 3", "--args と一緒に使う"),
        ("run a --args x --args-limit 0", "--args-limit の値 0"),
        ("run a --codepage 437", "--codepage の値 437"),
        ("run a --screen 320x200", "--screen の値 320x200: 1024x768 か 800x600 か 1280x720 か 640x480"),
        ("replay a t --record x", "replay では --record を使えない"),
        ("replay a", "sake の記録がありません"),
        ("summary a -o x", "summary では -o を使えない"),
        ("fetch", "探す語がありません"),
        ("triage a --by steps", "triage では --by を使えない"),
        ("fetch x --bench", "fetch では --bench を使えない"),
    ] {
        let error = parse(args(bad)).unwrap_err();
        assert!(error.contains(why), "{bad}: {error}");
    }
    assert!(parse(Vec::new()).unwrap_err().contains("コマンドがありません"));
}

#[test]
fn every_screen_is_chosen_by_its_name() {
    for screen in sake::run::Screen::ALL {
        let Ok(Command::Run { screen: chosen, .. }) = parse(["run", "a", "--screen", screen.name()].map(str::to_owned).to_vec()) else { panic!("{} を受けない", screen.name()) };
        assert_eq!(chosen, Some(screen));
    }
}
