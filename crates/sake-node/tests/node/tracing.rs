//! node/trace.mjs の記録・再生・縮小。記録の形はネイティブと同じなので、ネイティブのホストで録った記録と読み書きし合う。

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use sake::run::{Arguments, Library, MachineFont, Options, Program, Reference, Stdin};
use sake_host_native::NativeHost;
use sake_testkit::{HEADLESS_EXIT, HEADLESS_GOLDEN};
use sake_trace::{Trace, text};

use crate::common::{repository, wasm};
use crate::tools::guests;

fn node(words: &[&str], paths: &[&Path], rest: &[&str]) -> Output {
    let mut command = Command::new("node");
    command.arg(repository().join("node/trace.mjs")).arg(wasm()).args(words).args(paths).args(rest);
    command.output().unwrap()
}

fn code(output: &Output) -> i32 {
    output.status.code().unwrap_or_else(|| panic!("{}", String::from_utf8_lossy(&output.stderr)))
}

fn read(path: &Path) -> Trace {
    text::parse(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// ネイティブの再生と同じ呼び方で、`trace` を `program` で再生できるか。
fn replays_here(trace: &Trace, program: Program<'_>) -> bool {
    let options = trace.header.options().unwrap();
    sake_windows::trace::replay(trace, &mut Reference, program, options).is_ok()
}

/// Node で録った記録はネイティブでも、ネイティブで録った記録は Node でも、同じ実行として再生できる。縮めた記録も同じ。
#[test]
fn a_run_recorded_on_node_replays_and_minimizes_on_both_hosts() {
    let dir = guests("trace");
    let exe = dir.join("headless.exe");
    let bytes = std::fs::read(&exe).unwrap();
    let program = || Program::exe(&bytes).named(sake::run::ExeName::new("headless.exe").unwrap());
    let recorded = dir.join("node.trace");
    let exit = i32::try_from(HEADLESS_EXIT).unwrap();
    let output = node(&["record"], &[&exe, &recorded], &["--codepage", "1252"]);
    assert_eq!(code(&output), exit, "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(HEADLESS_GOLDEN));
    assert!(replays_here(&read(&recorded), program()));

    // 記録の実行は記憶域にファイルを残すので、作り直してからネイティブで録る。
    let dir = guests("trace");
    let options = Options { code_page: sake::run::CodePage::Western, ..Options::default() };
    let (_, native, _) = sake_windows::trace::record(NativeHost::new(dir.clone()), &mut Reference, program(), options);
    let native_file = dir.join("native.trace");
    std::fs::write(&native_file, text::write(&native)).unwrap();
    std::fs::remove_file(dir.join("data.txt")).unwrap();
    let replayed = node(&["replay"], &[&exe, &native_file], &[]);
    assert_eq!(code(&replayed), 0, "{}", String::from_utf8_lossy(&replayed.stderr));
    assert!(replayed.stdout.is_empty());

    let small = dir.join("small.trace");
    assert_eq!(code(&node(&["minimize"], &[&exe, &native_file, &small], &[])), 0);
    let minimized = read(&small);
    assert!(minimized.events.len() < native.events.len());
    assert!(replays_here(&minimized, program()));
    assert_eq!(code(&node(&["minimize"], &[&exe, &native_file, &small], &["--keep-output", "write.read.text=sake-wrote"])), 0);
    assert_eq!(code(&node(&["minimize"], &[&exe, &native_file, &small], &["--keep-output", "not-in-the-output"])), 1);

    let broken = text::write(&native).lines().filter(|line| !line.starts_with("write ")).collect::<Vec<_>>().join("\n");
    std::fs::write(&native_file, broken).unwrap();
    assert_eq!(code(&node(&["replay"], &[&exe, &native_file], &[])), 1);
    assert_eq!(code(&node(&["replay"], &[&exe, &native_file], &["--steps", "5"])), 2);
    let stopped = node(&["record"], &[&exe, &native_file], &["--steps", "5"]);
    assert_eq!(code(&stopped), 125);
}

/// 添える DLL・機械のフォント・標準入力・引数は実行するものの一部で、Node の記録はネイティブで同じものを添えた再生と合う。
#[test]
fn what_goes_with_the_program_is_recorded_on_node() {
    let dir = guests("trace-program");
    let exe = dir.join("headless.exe");
    let bytes = std::fs::read(&exe).unwrap();
    let fonts: PathBuf = dir.join("fonts");
    std::fs::create_dir_all(&fonts).unwrap();
    let supplied = sake_testkit::machine_fonts().unwrap();
    for (name, bytes) in &supplied {
        std::fs::write(fonts.join(name), bytes).unwrap();
    }
    std::fs::write(dir.join("Beside.DLL"), b"not loaded by this guest").unwrap();
    let stdin = dir.join("input.bin");
    std::fs::write(&stdin, b"one\ntwo\n").unwrap();
    let recorded = dir.join("node.trace");
    let output = node(&["record"], &[&exe, &recorded], &["--codepage", "1252", "--fonts", fonts.to_str().unwrap(), "--stdin", stdin.to_str().unwrap(), "--measured-font-list", "--", "a b", "c"]);
    assert_eq!(code(&output), i32::try_from(HEADLESS_EXIT).unwrap(), "{}", String::from_utf8_lossy(&output.stderr));

    let libraries = [Library { name: "Beside.DLL", bytes: b"not loaded by this guest"[..].into() }];
    let machine: Vec<_> = supplied.iter().map(|(name, bytes)| MachineFont { name, bytes }).collect();
    let whole = Program::exe(&bytes)
        .named(sake::run::ExeName::new("headless.exe").unwrap())
        .with_libraries(&libraries)
        .with_fonts(&machine)
        .listing(sake::run::FontList::Measured)
        .with_arguments(Arguments::new("\"a b\" c").unwrap())
        .with_stdin(Stdin::Pipe(b"one\ntwo\n"));
    let trace = read(&recorded);
    assert!(replays_here(&trace, whole));
    assert!(!replays_here(&trace, whole.with_arguments(Arguments::NONE)));
    assert!(!replays_here(&trace, whole.with_libraries(&[])));
}

/// 計測しながら録った記録は、同じ実行器でも、違う実行器 (`--cross`) でも再生でき、再生の計測の記録も書く。
#[test]
fn a_recorded_run_is_profiled_and_replayed_on_node() {
    let dir = guests("trace-profile");
    let exe = dir.join("headless.exe");
    let trace = dir.join("node.trace");
    let exit = i32::try_from(HEADLESS_EXIT).unwrap();
    let prof = |profile: &Path, rest: &[&str]| {
        let mut command = Command::new("node");
        command.arg(repository().join("node/prof.mjs")).arg(wasm()).arg(&exe).arg(&dir).arg("-o").arg(profile).args(["--codepage", "1252"]).args(rest);
        command.output().unwrap()
    };
    let written = |profile: &Path| std::fs::read_to_string(profile).unwrap();
    let recorded = dir.join("recorded.sakeprof");
    let output = prof(&recorded, &["--record", trace.to_str().unwrap()]);
    assert_eq!(code(&output), exit, "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(HEADLESS_GOLDEN));
    assert!(written(&recorded).starts_with("sake-prof 2"));

    // 終了コードが 0 なら、計測の記録も書いている。
    let replays = |profile: &str, rest: &[&str]| {
        let profile = dir.join(profile);
        let mut words = rest.to_vec();
        words.extend(["--replay", trace.to_str().unwrap()]);
        let output = prof(&profile, &words);
        assert_eq!(code(&output), 0, "{}", String::from_utf8_lossy(&output.stderr));
        assert!(written(&profile).starts_with("sake-prof 2"));
    };
    replays("replayed.sakeprof", &[]);

    // 翻訳した実行の記録を参照実行器で再生するのは、`--cross` だけ。
    let refused = dir.join("refused.sakeprof");
    assert_eq!(code(&prof(&refused, &["--reference", "--replay", trace.to_str().unwrap()])), 3);
    assert!(!refused.exists());
    replays("crossed.sakeprof", &["--reference", "--cross"]);
    replays("baseline.sakeprof", &["--baseline", "--cross"]);
}

/// 入力の台本と仮想の時計で Node が録った記録は、同じ指定でネイティブのホストが録った記録と、同じやり取りになる。
#[test]
fn a_scripted_run_on_the_virtual_clock_is_recorded_on_node_as_on_the_native_host() {
    const SCRIPT: &str = "input 1000000 move 640 600\ninput 1000000 button left down\ninput 1100000 button left up\n";
    const LIMIT: u64 = 100_000;
    let dir = guests("trace-script");
    let (exe, script, trace) = (dir.join("benchclick.exe"), dir.join("inputs.txt"), dir.join("node.trace"));
    std::fs::write(&script, SCRIPT).unwrap();
    let output = Command::new("node")
        .arg(repository().join("node/prof.mjs"))
        .arg(wasm())
        .arg(&exe)
        .arg(&dir)
        .arg("-o")
        .arg(dir.join("recorded.sakeprof"))
        .args(["--codepage", "1252", "--reference", "--virtual-clock", "--steps", &LIMIT.to_string(), "--input"])
        .arg(&script)
        .arg("--record")
        .arg(&trace)
        .output()
        .unwrap();

    assert!(trace.exists(), "{}", String::from_utf8_lossy(&output.stderr));
    let recorded = read(&trace);
    // 記録の実行は記憶域にフォルダーを残すので、作り直してからネイティブで録る。
    let dir = guests("trace-script");
    let bytes = std::fs::read(&exe).unwrap();
    let host = NativeHost::new(dir.clone()).with_virtual_clock().with_script(text::inputs(SCRIPT).unwrap()).with_output_to(std::rc::Rc::default());
    let program = Program::exe(&bytes).named(sake::run::ExeName::new("benchclick.exe").unwrap());
    let options = Options { code_page: sake::run::CodePage::Western, step_limit: LIMIT, ..Options::default() };
    let (_, native, _) = sake_windows::trace::record(host, &mut Reference, program, options);
    assert_eq!(recorded.events, native.events);
    assert_eq!(recorded.end, native.end);
    assert!(native.events.iter().any(|event| matches!(event, sake_trace::Event::Input { .. })));
}
