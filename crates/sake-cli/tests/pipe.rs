//! `sake pipe` の段と、読み手が先に閉じたコマンドの終わり方。

#[path = "common/run.rs"]
mod run;

use std::io::Write;
use std::process::{Command, Stdio};

use run::exits;
use sake_testkit::GUESTS;

/// `dir` に `contents` を `name` の名前で置く。
fn placed(dir: &sake_harness::Scratch, name: &str, contents: &[u8]) -> std::io::Result<std::ffi::OsString> {
    let path = dir.join(name);
    std::fs::write(&path, contents)?;
    Ok(path.into_os_string())
}

/// 読み手を確かめる三つの OS のコマンドを置いた所。
struct Commands {
    dir: sake_harness::Scratch,
    /// Linux の cat。
    linux: std::ffi::OsString,
    /// 標準入力の読み方を書く Windows のゲスト。
    windows: std::ffi::OsString,
    /// その終わりの値。
    exit: Option<i32>,
}

fn commands(name: &str) -> std::io::Result<Commands> {
    let dir = sake_harness::Scratch::new(name)?;
    let guest = GUESTS.iter().find(|guest| guest.name == "stdinpipe").ok_or_else(|| std::io::Error::other("stdinpipe のゲストが無い"))?;
    let linux = placed(&dir, "cat", sake_testkit::linux::CAT)?;
    let windows = placed(&dir, guest.file, guest.exe)?;
    Ok(Commands { dir, linux, windows, exit: i32::try_from(guest.exit).ok() })
}

/// 起動したコマンドの標準出力の読み手。
enum Reader {
    /// 終わりまで読む。
    Stays,
    /// 何も読まずに閉じる。
    Left,
}

/// `args` の sake を動かし、読み手が `reader` の状態になってから標準入力に `input` を渡す。
fn given_input(args: &[&std::ffi::OsStr], reader: Reader, input: &[u8]) -> std::io::Result<std::process::Output> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_sake")).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    if matches!(reader, Reader::Left) {
        drop(child.stdout.take());
    }
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(input)?;
    }
    child.wait_with_output()
}

/// 標準出力の読み手が先に閉じたら、Linux と Mac のコマンドは SIGPIPE (終わりの値 141) で終わる。Windows のプログラムは
/// WriteFile が失敗を返すだけで、終わりまで動く。
#[test]
fn a_command_whose_reader_left_ends_like_the_system() {
    let Commands { dir, linux, windows, exit } = commands("unread").unwrap();
    // 標準出力の読み手を閉じてから標準入力を渡すので、コマンドは必ず閉じた後に書く。
    let closed = |args: &[&std::ffi::OsStr]| {
        let output = given_input(args, Reader::Left, b"input").unwrap();
        (output.status.code(), String::from_utf8_lossy(&output.stderr).into_owned())
    };
    assert_eq!(closed(&["linux".as_ref(), &linux]), (Some(141), "sake: Signal(13)\n".to_owned()));
    // read(0, rsp-64, 16); write(1, rsp-64, 3); exit(0)
    let mac = placed(&dir, "write", &sake_testkit::mac::program(&[
        0xBF, 0, 0, 0, 0, 0x48, 0x8D, 0x74, 0x24, 0xC0, 0xBA, 16, 0, 0, 0, 0xB8, 3, 0, 0, 2, 0x0F, 5, //
        0xBF, 1, 0, 0, 0, 0x48, 0x8D, 0x74, 0x24, 0xC0, 0xBA, 3, 0, 0, 0, 0xB8, 4, 0, 0, 2, 0x0F, 5, //
        0x31, 0xFF, 0xB8, 1, 0, 0, 2, 0x0F, 5,
    ], &[]).unwrap()).unwrap();
    let (status, said) = closed(&["mac".as_ref(), &mac]);
    assert_eq!(status, Some(141), "{said}");
    assert_eq!(closed(&["run".as_ref(), &windows, "--stdin".as_ref(), "-".as_ref()]), (exit, String::new()));
}

/// Linux・Mac・Windows の段は、どの順でも前の段の出力を次の段の入力にする。
#[test]
fn a_pipe_joins_linux_mac_and_windows_in_any_order() {
    let Commands { dir, linux, windows, exit } = commands("pipe").unwrap();
    // read(0, rsp-64, 16); write(1, rsp-64, 読んだ長さ); exit(0)
    let mac = placed(&dir, "copy", &sake_testkit::mac::program(&[
        0xBF, 0, 0, 0, 0, 0x48, 0x8D, 0x74, 0x24, 0xC0, 0xBA, 16, 0, 0, 0, 0xB8, 3, 0, 0, 2, 0x0F, 5, //
        0x89, 0xC2, 0xBF, 1, 0, 0, 0, 0xB8, 4, 0, 0, 2, 0x0F, 5, //
        0x31, 0xFF, 0xB8, 1, 0, 0, 2, 0x0F, 5,
    ], &[]).unwrap()).unwrap();
    let piped = |commands: &[&std::ffi::OsStr]| {
        let stages = commands.iter().enumerate().flat_map(|(at, exe)| (at > 0).then(|| std::ffi::OsStr::new("--")).into_iter().chain([*exe]));
        let args: Vec<_> = std::iter::once(std::ffi::OsStr::new("pipe")).chain(stages).collect();
        let output = given_input(&args, Reader::Stays, b"input").unwrap();
        (output.status.code(), String::from_utf8_lossy(&output.stdout).into_owned())
    };
    let (status, said) = piped(&[&linux, &mac, &windows]);
    assert!(status == exit && said.contains(" [input]\r\n"), "{status:?} {said}");
    // Windows の段の出力 (その読み方の記録) を、Linux と Mac の段が受ける。
    let (status, said) = piped(&[&windows, &linux]);
    assert!(status == Some(0) && said.contains(" [input]\r\n"), "{status:?} {said}");
    let (status, said) = piped(&[&windows, &mac]);
    assert!(status == Some(0) && said.starts_with("arguments="), "{status:?} {said}");
    exits(&["pipe".as_ref(), &linux], 2).unwrap();
    exits(&["pipe".as_ref(), &linux, "--".as_ref()], 2).unwrap();
}

/// `args` の sake に `input` を渡して動かし、終了コードが 0 で、標準出力が `said` であることを確かめる。
fn says(args: &[&std::ffi::OsStr], input: &[u8], said: &str) -> std::io::Result<()> {
    let output = given_input(args, Reader::Stays, input)?;
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!((output.status.code(), String::from_utf8_lossy(&output.stdout).as_ref()), (Some(0), said), "{errors}");
    Ok(())
}

/// GUI の段は、入力の一行ごとに agent の命令の手順を実行して、読んだ値を一行で次の段へ渡す。
#[test]
fn a_gui_stage_passes_each_line_through_the_application() {
    let dir = sake_harness::Scratch::new("pipe-gui").unwrap();
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../guest/mac");
    sake_guestbuild::mac::objc(&source, &dir.join("built"), "upper", false).unwrap();
    let app = dir.join("built/upper").into_os_string();
    // write の段は、二行目に改行の無い入力を渡す。
    let linux = placed(&dir, "cat", sake_testkit::linux::CAT).unwrap();
    // 同じ実行ファイルを `.app` の束にしても、段は束の中の実行ファイルを動かす。
    let bundle = dir.join("Upper.app");
    std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
    std::fs::copy(dir.join("built/upper"), bundle.join("Contents/MacOS/upper")).unwrap();
    std::fs::write(bundle.join("Contents/Info.plist"), "<plist version=\"1.0\"><dict><key>CFBundleExecutable</key><string>upper</string></dict></plist>").unwrap();
    for app in [app, bundle.into_os_string()] {
        let mut args: Vec<std::ffi::OsString> = vec!["pipe".into(), linux.clone(), "--".into(), "gui".into()];
        for command in ["set edit \"\"", "click button \"Convert\"", "read #4"] {
            args.extend(["-c".into(), command.into()]);
        }
        args.extend([app, "--".into(), linux.clone()]);
        says(&args.iter().map(std::ffi::OsString::as_os_str).collect::<Vec<_>>(), b"hello\nsake pipe", "HELLO\nSAKE PIPE\n").unwrap();
    }
    drop(dir);
}

/// Linux の GUI の段は、時限で起き続けるアプリにも一行ごとの手順を実行する。
#[test]
fn a_linux_gui_stage_passes_each_line_through_the_application() {
    let dir = sake_harness::Scratch::new("pipe-gui-linux").unwrap();
    let linux = placed(&dir, "cat", sake_testkit::linux::CAT).unwrap();
    let app = placed(&dir, "atspi", sake_testkit::linux::ATSPI).unwrap();
    let mut args: Vec<&std::ffi::OsStr> = vec!["pipe".as_ref(), &linux, "--".as_ref(), "gui".as_ref()];
    for command in ["set #4", "click button \"Greet\"", "read #3"] {
        args.extend(["-c".as_ref(), std::ffi::OsStr::new(command)]);
    }
    args.extend([app.as_os_str(), "blink".as_ref()]);
    says(&args, b"ab\ncd\n", "hello ab\nhello cd\n").unwrap();
    drop(dir);
}

/// Linux の GUI の段にも `--mount` でホストのものを渡せる (動的リンカが要る実行ファイルは、渡すと始まって終わりの値を返す)。
#[test]
fn a_linux_gui_stage_mounts_the_dynamic_loader() {
    let dir = sake_harness::Scratch::new("pipe-gui-mount").unwrap();
    let loader = placed(&dir, "loader", sake_testkit::linux::LOADER).unwrap();
    let app = placed(&dir, "dynamic", sake_testkit::linux::DYNAMIC).unwrap();
    let mut mount = std::ffi::OsString::from(format!("{}=", sake_testkit::linux::LOADER_PLACE));
    mount.push(&loader);
    let linux = placed(&dir, "cat", sake_testkit::linux::CAT).unwrap();
    let output = given_input(&["pipe".as_ref(), &linux, "--".as_ref(), "gui".as_ref(), "--mount".as_ref(), &mount, "-c".as_ref(), "read #1".as_ref(), &app], Reader::Stays, b"input").unwrap();
    drop(dir);
    assert_eq!(output.status.code(), Some(42), "{}", String::from_utf8_lossy(&output.stderr));
}
