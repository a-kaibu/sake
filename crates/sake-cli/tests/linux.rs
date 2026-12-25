//! `sake linux`: 静的リンクの i386 の Linux の実行ファイルを、コマンドの標準入出力と引数で動かす。

use std::io::Write as _;
use std::process::{Command, Output, Stdio};

use sake_testkit::linux;

/// `exe` を置き、`options`・実行ファイル・`arguments` の順の引数と、標準入力 `input` で `sake linux` を動かした結果。
fn sake(exe: &[u8], options: &[&str], arguments: &[&str], input: &[u8]) -> std::io::Result<Output> {
    let dir = sake_harness::Scratch::new("linux")?;
    let path = dir.join("guest");
    std::fs::write(&path, exe)?;
    let mut child = Command::new(env!("CARGO_BIN_EXE_sake"))
        .arg("linux")
        .args(options)
        .arg(&path)
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut stdin = child.stdin.take().ok_or(std::io::ErrorKind::BrokenPipe)?;
    std::thread::scope(|scope| {
        // 読まずに終わるゲストもあるので、書けなくてもよい。
        scope.spawn(move || drop(stdin.write_all(input)));
        child.wait_with_output()
    })
}

#[test]
fn the_linux_command_passes_arguments_and_streams() {
    // 実行ファイルの後ろの `--steps` は、ゲストの引数。
    let echo = sake(linux::ECHO, &["--steps", "100000"], &["a", "--steps", "日本"], b"").unwrap();
    assert_eq!((String::from_utf8_lossy(&echo.stdout).as_ref(), echo.status.code()), ("a --steps 日本\n", Some(0)));
    let text: Vec<u8> = (0..100_000u32).flat_map(u32::to_le_bytes).collect();
    let cat = sake(linux::CAT, &[], &[], &text).unwrap();
    assert!(cat.stdout == text && cat.stderr.is_empty() && cat.status.success());
    let stack = sake(linux::STACK, &["--env", "NAME=value"], &[], b"").unwrap();
    assert!(String::from_utf8_lossy(&stack.stdout).contains("\nNAME=value\n"));
    assert_eq!(stack.status.code(), Some(44));
}

#[test]
fn the_linux_command_tells_how_the_guest_ended() {
    for (name, code) in [("undefined", 132), ("breakpoint", 133), ("divide", 136), ("read-null", 139)] {
        assert_eq!(sake(linux::FAULT, &[], &[name], b"").unwrap().status.code(), Some(code), "{name}");
    }
    let limited = sake(linux::CAT, &["--steps", "3"], &[], b"").unwrap();
    assert_eq!(limited.status.code(), Some(125));
    assert!(String::from_utf8_lossy(&limited.stderr).contains("StepLimit"));
    assert_eq!(sake(b"MZ", &[], &[], b"").unwrap().status.code(), Some(125));
    for options in [&["--env", "NAME"][..], &["--steps", "many"], &["--unknown"]] {
        assert_eq!(sake(linux::CAT, options, &[], b"").unwrap().status.code(), Some(2), "{options:?}");
    }
}
