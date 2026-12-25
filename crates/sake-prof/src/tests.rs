//! 読み方 (表・畳んだ連なり・比較・フレームグラフ) と引数の試験。

use std::path::PathBuf;

use proptest::prelude::*;
use sake_meter::profile::{Meta, Profile, Row};

use crate::cli::{Command, DEFAULT_ARGS_LIMIT, DEFAULT_EVERY, Device, Engine, Measure, parse};
use crate::flame::{escape, html, quote, tree_json};
use crate::report::{OUTSIDE, Weight, diff, flat, folded, leaf, percent, signed, top, total};

pub(crate) fn row(stack: &[&str], self_ns: u64, steps: u64) -> Row {
    Row { stack: stack.iter().map(|name| (*name).to_owned()).collect(), self_ns, calls: 1, steps, alloc_bytes: 0, allocs: 0 }
}

fn sample() -> Profile {
    Profile {
        meta: Meta { unbalanced: 0, clock_reads: 10, read_cost_ns: 20, sampling: None, dropped: 0 },
        rows: vec![
            row(&[], 100, 0),
            row(&["[段] 実行"], 300, 40),
            row(&["[段] 実行", "[ゲスト] f"], 500, 60),
            // 再帰: 同じ名前が二度現れても含む値は一度。
            row(&["[段] 実行", "[ゲスト] f", "[ゲスト] f"], 100, 0),
            row(&["[段] サービス", "[API] kernel32!Sleep"], 1000, 0),
        ],
        ..Profile::default()
    }
}

#[test]
fn weights_are_read_back_by_name() {
    for weight in Weight::ALL {
        assert_eq!(Weight::from_name(weight.name()), Some(weight));
    }
    assert_eq!(Weight::from_name("cpu"), None);
    assert_eq!(Weight::Time.show(1_234_567), "1.234ms");
    assert_eq!(Weight::Bytes.show(1536), "1.5KiB");
    assert_eq!(Weight::Steps.show(42), "42");
}

#[test]
fn top_counts_own_and_cumulative_values_once_per_row() {
    let profile = sample();
    let table = flat(&profile, Weight::Time);
    let find = |name: &str| table.iter().find(|row| row.name == name).unwrap().clone();
    assert_eq!(table[0].name, "[API] kernel32!Sleep");
    assert_eq!((find("[ゲスト] f").own, find("[ゲスト] f").cum), (600, 600));
    assert_eq!((find("[段] 実行").own, find("[段] 実行").cum), (300, 900));
    assert_eq!((find(OUTSIDE).own, find(OUTSIDE).cum), (100, 100));
    assert_eq!(leaf(&profile.rows[0]), OUTSIDE);
    assert_eq!(percent(1, 3), "33.3%");
    assert_eq!(percent(1, 0), "0.0%");
    assert_eq!(Weight::Calls.of(&profile.rows[1]), 1);
    let text = top(&profile, Weight::Time, Some("ゲスト"), 10);
    assert!(text.contains("[ゲスト] f") && !text.contains("[API]"), "{text}");
    assert!(text.contains("時計を読んだ回数 10"), "{text}");
    assert!(!text.contains("警告"));
    let mut broken = profile.clone();
    broken.meta.unbalanced = 2;
    assert!(top(&broken, Weight::Time, None, 1).contains("警告: 閉じ忘れた枠が 2 個"));
    assert_eq!(top(&profile, Weight::Steps, None, 1).lines().filter(|line| line.contains("[ゲスト] f")).count(), 1);
}

#[test]
fn folded_stacks_keep_every_nonzero_row() {
    let text = folded(&sample(), Weight::Steps);
    assert_eq!(text, "[段] 実行 40\n[段] 実行;[ゲスト] f 60\n");
    assert!(folded(&sample(), Weight::Time).starts_with(&format!("{OUTSIDE} 100\n")));
}

#[test]
fn diff_shows_what_moved_between_two_profiles() {
    let base = sample();
    let mut new = sample();
    new.rows[4].self_ns = 100;
    new.rows.push(row(&["[段] 実行", "[段] 持ち上げ(SSA)"], 50, 0));
    let text = diff(&base, &new, Weight::Time, 3);
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines[0].contains("旧 0.002ms → 新 0.001ms (-0.000ms)") || lines[0].contains("-0.000ms"), "{text}");
    assert!(lines[2].contains("[API] kernel32!Sleep") && lines[2].contains("-0.000ms"), "{text}");
    assert!(lines[3].contains("[段] 持ち上げ(SSA)") || lines[3].contains("[段] サービス"), "{text}");
    assert_eq!(signed(Weight::Steps, -5), "-5");
    assert_eq!(signed(Weight::Steps, 5), "+5");
}

#[test]
fn the_flame_graph_holds_every_frame_and_no_raw_markup() {
    assert_eq!(quote("a\"b<\\>&\n"), "\"a\\u0022b\\u003c\\u005c\\u003e\\u0026\\u000a\"");
    assert_eq!(escape("<a&b>"), "&lt;a&amp;b&gt;");
    let json = tree_json(&sample());
    assert!(json.starts_with("{\"n\":\"全体\",\"v\":[2000,100,0,0,5]"), "{json}");
    let mut profile = sample();
    profile.rows.push(row(&["[ゲスト] </script><b>"], 1, 0));
    let page = html(&profile, "題 <x>");
    assert!(page.contains("<title>題 &lt;x&gt;</title>"));
    assert!(!page.contains("</script><b>"), "名前が script を閉じてしまう");
    for name in ["[段] 実行", "[ゲスト] f", "[API] kernel32!Sleep"] {
        assert!(page.contains(name), "{name}");
    }
    assert!(!page.contains("@TREE@") && !page.contains("@NOTES@") && !page.contains("@WEIGHTS@") && !page.contains("@TITLE@"));
}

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

proptest! {
    /// どんな記録でも、自分だけの値の和は全体の値で、含む値は自分だけの値より小さくなく、全体を超えない。
    #[test]
    fn any_profile_keeps_its_total_in_the_table(rows in proptest::collection::vec((proptest::collection::vec(0u8..4, 0..4), 0u64..1_000_000), 0..30)) {
        let names = ["[段] 実行", "[ゲスト] f", "[API] a!b", "[kome] grant"];
        let rows = rows.into_iter().map(|(stack, ns)| Row { stack: stack.into_iter().map(|at| names[usize::from(at)].to_owned()).collect(), self_ns: ns, calls: 1, steps: 0, alloc_bytes: 0, allocs: 0 }).collect();
        let profile = Profile { meta: Meta::default(), rows, ..Profile::default() };
        let whole = total(&profile, Weight::Time);
        let table = flat(&profile, Weight::Time);
        prop_assert_eq!(table.iter().map(|row| row.own).sum::<u64>(), whole);
        for row in &table {
            prop_assert!(row.own <= row.cum && row.cum <= whole);
        }
        // 木の根は全体の値を持つ。
        let json = tree_json(&profile);
        let prefix = format!("{{\"n\":\"全体\",\"v\":[{whole},");
        prop_assert!(json.starts_with(&prefix));
    }
}
