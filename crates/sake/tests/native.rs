//! 実ホスト: OS のファイルと時計の上で、縦断シナリオが Windows 実機と同じ結果になる。
//! 標準出力はプロセスの標準出力へ書くので、`sake` コマンドとして動かして確かめる。

use std::process::Command;

use sake_testkit::{HEADLESS, HEADLESS_DATA, HEADLESS_EXIT, HEADLESS_GOLDEN};

#[test]
fn the_command_runs_headless_like_windows() {
    let dir = std::env::temp_dir().join(format!("sake-native-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("headless.exe"), HEADLESS).unwrap();
    // 名前の大文字と小文字は区別しない。
    std::fs::write(dir.join("DATA.TXT"), HEADLESS_DATA).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_sake")).arg("run").arg(dir.join("headless.exe")).output().unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(HEADLESS_GOLDEN));
    assert!(output.stderr.is_empty(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(output.status.code(), Some(i32::try_from(HEADLESS_EXIT).unwrap()));
}

#[test]
fn bad_arguments_exit_with_usage() {
    let output = Command::new(env!("CARGO_BIN_EXE_sake")).arg("walk").output().unwrap();
    assert_eq!(output.status.code(), Some(2));
}
