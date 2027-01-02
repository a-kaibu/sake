//! node/run.mjs が Windows の実行ファイルに添えるもの (同じディレクトリの DLL、引数、標準入力)。

use std::process::Command;

use sake::run::{Options, Program, Reference};
use sake_host_native::NativeHost;
use sake_testkit::{DLLBASE, DLLMOD, HEADLESS_EXIT};

use crate::common::{WESTERN, repository, run_args, wasm};
use crate::tools::guests;

/// 同じディレクトリの DLL を読むゲストは、Node でも Windows 実機の記録と同じ出力になる。
#[test]
fn the_dlls_beside_the_program_are_loaded_on_node() {
    let dir = guests("beside");
    let golden = std::fs::read(repository().join("guest/dll.golden")).unwrap();
    for (name, bytes) in [("dll.exe", sake_testkit::DLL), ("dllbase.dll", DLLBASE), ("dllmod.dll", DLLMOD)] {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
    for reference in [false, true] {
        let ran = run_args(&dir, "dll.exe", reference, &WESTERN);
        assert_eq!(ran.code, Some(i32::try_from(sake_testkit::DLL_EXIT).unwrap()));
        assert_eq!(String::from_utf8_lossy(&ran.stdout), String::from_utf8_lossy(&golden));
    }
}

/// 引数と標準入力を読むゲストは、Node でも Windows 実機の記録と同じ出力になる。
#[test]
fn a_run_on_node_takes_the_arguments_and_input() {
    let dir = guests("given");
    std::fs::write(dir.join("stdinpipe.exe"), sake_testkit::STDINPIPE).unwrap();
    let input = dir.join("input.bin");
    std::fs::write(&input, b"first\r\nsecond").unwrap();
    let golden = std::fs::read(repository().join("guest/stdinpipe.golden")).unwrap();
    let given = ["--codepage", "1252", "--stdin", input.to_str().unwrap(), "--", "one", "two words", "three"];
    for reference in [false, true] {
        let ran = run_args(&dir, "stdinpipe.exe", reference, &given);
        assert_eq!(ran.code, Some(i32::try_from(HEADLESS_EXIT).unwrap()));
        assert_eq!(String::from_utf8_lossy(&ran.stdout), String::from_utf8_lossy(&golden));
    }
}

/// 仮想の時計の上で入力の台本を届ける Node の実行は、ネイティブのホストと同じ出力と命令の数になる。
#[test]
fn a_script_on_the_virtual_clock_runs_on_node_as_on_the_native_host() {
    const SCRIPT: &str = "input 1000000000 move 640 600\ninput 1000000000 button left down\ninput 1100000000 button left up\n";
    const LIMIT: u64 = 3_000_000;
    let dir = guests("script");
    let script = dir.join("inputs.txt");
    std::fs::write(&script, SCRIPT).unwrap();
    let profile = dir.join("script.sakeprof");
    let output = Command::new("node")
        .arg(repository().join("node/prof.mjs"))
        .arg(wasm())
        .arg(dir.join("benchclick.exe"))
        .arg(&dir)
        .arg("-o")
        .arg(&profile)
        .args(["--codepage", "1252", "--no-guest", "--virtual-clock", "--steps", &LIMIT.to_string(), "--input"])
        .arg(&script)
        .output()
        .unwrap();

    let bytes = std::fs::read(dir.join("benchclick.exe")).unwrap();
    let mut host = NativeHost::new(dir.clone()).with_virtual_clock().with_script(sake_trace::text::inputs(SCRIPT).unwrap()).with_output_to(std::rc::Rc::default());
    let program = Program::exe(&bytes).named(sake::run::ExeName::new("benchclick.exe").unwrap());
    let options = Options { code_page: sake::run::CodePage::Western, step_limit: LIMIT, ..Options::default() };
    let native = sake_windows::run_program(&mut host, &mut Reference, program, options);
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(said.contains(&format!("({} 命令、{:?})", native.steps, native.end)), "{said} / {native:?}");
    let printed = String::from_utf8_lossy(&output.stdout);
    assert!(printed.contains("benchclick: done"), "{printed}");
}

/// sake_node.wasm を読み込んだ後の入口は process.exit を呼ばない: Node 24 は process.exit で裏の Sparkplug の翻訳を
/// isolate を片付けずに待ち、その翻訳が GC を待っていると終わらない。数千回に一度しか起きないので、形で確かめる。
#[test]
fn entries_end_without_process_exit_after_loading_wasm() {
    for entry in ["node/run.mjs", "node/trace.mjs"] {
        let source = std::fs::read_to_string(repository().join(entry)).unwrap();
        let (_, loaded) = source.split_once("await sake.load(").unwrap();
        assert!(!loaded.contains("process.exit("), "{entry}: process.exitCode に置いて module の終わりまで進む");
    }
}
