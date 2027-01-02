//! node/run.mjs が Windows の実行ファイルに添えるもの (同じディレクトリの DLL、引数、標準入力)。

use sake_testkit::{DLLBASE, DLLMOD, HEADLESS_EXIT};

use crate::common::{WESTERN, repository, run_args};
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
