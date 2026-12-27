//! sake のコマンド: OS の機能を使うホストの上で、縦断シナリオが Windows 実機と同じ結果になり、実行を
//! 記録・再生・縮小し (`--fonts` の機械のフォントも実行するものの一部)、`--bench` でクリックを待つゲストを進め、`--compat` で互換設定を対象にだけ当てる。
//! 標準出力はプロセスの標準出力へ書くので、`sake` コマンドとして動かして確かめる。

use std::io::{Read, Write};
use std::net::{TcpListener, UdpSocket};
use std::process::{Command, Stdio};

use sake_testkit::{AUDIO, AUDIO_EXIT, GUESTS, HEADLESS, HEADLESS_DATA, HEADLESS_EXIT, HEADLESS_GOLDEN};
use sha2::{Digest, Sha256};

#[test]
fn the_command_runs_headless_like_windows() {
    let dir = sake_harness::Scratch::new("native").unwrap();
    std::fs::write(dir.join("headless.exe"), HEADLESS).unwrap();
    // 名前の大文字と小文字は区別しない。
    std::fs::write(dir.join("DATA.TXT"), HEADLESS_DATA).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_sake")).arg("run").arg(dir.join("headless.exe")).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(HEADLESS_GOLDEN));
    assert!(output.stderr.is_empty(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(output.status.code(), Some(i32::try_from(HEADLESS_EXIT).unwrap()));
}

#[test]
fn bad_arguments_exit_with_usage() {
    let output = Command::new(env!("CARGO_BIN_EXE_sake")).arg("walk").output().unwrap();
    assert_eq!(output.status.code(), Some(2));
}

fn sake(args: &[&std::ffi::OsStr]) -> std::io::Result<std::process::Output> {
    Command::new(env!("CARGO_BIN_EXE_sake")).args(args).output()
}

/// `sake` を引数 `args` で動かし、終了コードが `code` であることを確かめる (違えば標準エラーを見せる)。
fn exits(args: &[&std::ffi::OsStr], code: i32) -> std::io::Result<std::process::Output> {
    let output = sake(args)?;
    assert_eq!(output.status.code(), Some(code), "{}", String::from_utf8_lossy(&output.stderr));
    Ok(output)
}

/// ディレクトリ `dir` に headless のゲストとそのデータを置き、実行ファイルと記録のパスを返す。
fn headless_in(dir: &std::path::Path) -> std::io::Result<(std::path::PathBuf, std::path::PathBuf)> {
    let exe = dir.join("headless.exe");
    std::fs::write(&exe, HEADLESS)?;
    std::fs::write(dir.join("data.txt"), HEADLESS_DATA)?;
    Ok((exe, dir.join("run.trace")))
}

#[test]
fn the_command_records_replays_and_minimizes_a_native_run() {
    let dir = sake_harness::Scratch::new("trace").unwrap();
    let (exe, recorded) = headless_in(&dir.join(".")).unwrap();
    let small = dir.join("small.trace");
    let output = exits(&["record".as_ref(), exe.as_os_str(), recorded.as_os_str()], i32::try_from(HEADLESS_EXIT).unwrap()).unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(HEADLESS_GOLDEN));
    // 再生は実ホストのファイルを読まない。
    std::fs::remove_file(dir.join("data.txt")).unwrap();
    let replayed = exits(&["replay".as_ref(), exe.as_os_str(), recorded.as_os_str()], 0).unwrap();
    assert!(replayed.stdout.is_empty());
    exits(&["minimize".as_ref(), exe.as_os_str(), recorded.as_os_str(), small.as_os_str()], 0).unwrap();
    exits(&["replay".as_ref(), exe.as_os_str(), small.as_os_str()], 0).unwrap();
    let keep = |text: &str, code| exits(&["minimize".as_ref(), exe.as_os_str(), recorded.as_os_str(), small.as_os_str(), "--keep-output".as_ref(), text.as_ref()], code);
    keep("write.read.text=sake-wrote", 0).unwrap();
    keep("not-in-the-output", 1).unwrap();
    let original = std::fs::read_to_string(&recorded).unwrap();
    let broken = original.lines().filter(|line| !line.starts_with("write ")).collect::<Vec<_>>().join("\n");
    std::fs::write(&recorded, broken).unwrap();
    exits(&["replay".as_ref(), exe.as_os_str(), recorded.as_os_str()], 1).unwrap();
    drop(dir);
}

/// ディレクトリ `dir` の下の `fonts` に機械のフォントを置き、そのパスを返す。
fn fonts_in(dir: &std::path::Path) -> std::io::Result<std::path::PathBuf> {
    let fonts = dir.join("fonts");
    std::fs::create_dir_all(&fonts)?;
    for (name, bytes) in sake_testkit::machine_fonts().map_err(std::io::Error::other)? {
        std::fs::write(fonts.join(name), bytes)?;
    }
    Ok(fonts)
}

/// `--fonts` の機械のフォントは実行するものの一部: 記録はそれを添えた実行で、再生にも同じフォントが要る。
#[test]
fn machine_fonts_are_part_of_the_recorded_program() {
    let dir = sake_harness::Scratch::new("fonts").unwrap();
    let fonts = fonts_in(&dir.join(".")).unwrap();
    let (exe, recorded) = headless_in(&dir.join(".")).unwrap();
    let output = exits(&["record".as_ref(), exe.as_os_str(), recorded.as_os_str(), "--fonts".as_ref(), fonts.as_os_str()], i32::try_from(HEADLESS_EXIT).unwrap()).unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(HEADLESS_GOLDEN));
    exits(&["replay".as_ref(), exe.as_os_str(), recorded.as_os_str(), "--fonts".as_ref(), fonts.as_os_str()], 0).unwrap();
    // フォントを添えない再生は、記録と違う実行するもの。
    exits(&["replay".as_ref(), exe.as_os_str(), recorded.as_os_str()], 1).unwrap();
    // 書体の一覧も実行するものの一部: 同じ一覧の再生は記録と同じで、違う一覧の再生は記録と違う。
    let listed = "--measured-font-list";
    exits(&["record".as_ref(), exe.as_os_str(), recorded.as_os_str(), listed.as_ref()], i32::try_from(HEADLESS_EXIT).unwrap()).unwrap();
    exits(&["replay".as_ref(), exe.as_os_str(), recorded.as_os_str(), listed.as_ref()], 0).unwrap();
    exits(&["replay".as_ref(), exe.as_os_str(), recorded.as_os_str()], 1).unwrap();
    // フォントのファイルの無いディレクトリと、値の無い --fonts は使い方の誤り。
    exits(&["run".as_ref(), exe.as_os_str(), "--fonts".as_ref(), dir.join("none").as_os_str()], 2).unwrap();
    exits(&["run".as_ref(), exe.as_os_str(), "--fonts".as_ref()], 2).unwrap();
}

#[test]
fn replay_takes_its_settings_from_the_record() {
    let output = sake(&["replay".as_ref(), "a.exe".as_ref(), "b.trace".as_ref(), "--steps".as_ref(), "5".as_ref()]).unwrap();
    assert_eq!(output.status.code(), Some(2));
    for command in ["run", "record", "replay"] {
        let output = sake(&[command.as_ref(), "a.exe".as_ref(), "b.trace".as_ref(), "--keep-output".as_ref(), "x".as_ref()]).unwrap();
        assert_eq!(output.status.code(), Some(2), "{command} は --keep-output を受け付けない");
    }
}

/// 駆動の無い `sake run` では待ち続けるゲストが、`--bench` ではクリックを受けて終わる。
#[test]
fn the_command_clicks_a_waiting_guest_with_bench() {
    let dir = sake_harness::Scratch::new("bench").unwrap();
    std::fs::write(dir.join("benchclick.exe"), sake_testkit::BENCHCLICK).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_sake")).arg("run").arg(dir.join("benchclick.exe")).arg("--bench").output().unwrap();
    drop(dir);
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "window=0x00000001\r\nBENCH-WAIT 1 click\ndown x=0x00000280 y=0x00000258\r\nup x=0x00000280 y=0x00000258\r\nbenchclick: done\r\nBENCH-END\n"
    );
    assert!(String::from_utf8_lossy(&output.stderr).starts_with("sake: ベンチの台本が終わった"), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(output.status.code(), Some(0));
}

/// ゲスト `exe` を `sake agent` で動かして `commands` を渡し、終了コード 42 まで進んだ実行の標準出力と標準エラー出力。
fn agent_answers(name: &str, exe: &[u8], commands: &str) -> std::io::Result<(String, String)> {
    let dir = sake_harness::Scratch::new(name)?;
    let fonts = fonts_in(&dir.join("."))?;
    let path = dir.join(format!("{name}.exe"));
    std::fs::write(&path, exe)?;
    let mut child = Command::new(env!("CARGO_BIN_EXE_sake"))
        .arg("agent").arg(&path).arg("--fonts").arg(&fonts).args(["--codepage", "1252"])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    child.stdin.take().ok_or_else(|| std::io::Error::other("標準入力が無い"))?.write_all(commands.as_bytes())?;
    let output = child.wait_with_output()?;
    drop(dir);
    let (stdout, stderr) = (String::from_utf8_lossy(&output.stdout).into_owned(), String::from_utf8_lossy(&output.stderr).into_owned());
    if output.status.code() != Some(42) || !stdout.ends_with("exited 42\n.\n") {
        return Err(std::io::Error::other(format!("{:?}\n{stdout}\n{stderr}", output.status)));
    }
    Ok((stdout, stderr))
}

/// `sake agent` はスクリーンショット無しで画面の木を文字で返し、名指しした部品を押す。モーダルの MessageBoxA の間は
/// 持ち主の部品が使えないと木に載り、合う部品が二つある名前は番号で選ぶまで押さない。
#[test]
fn the_agent_reads_the_screen_and_presses_buttons() {
    let (stdout, stderr) = agent_answers("agent", sake_testkit::AGENTAPP, "click drawn \"Stage 1\"\nclick \"Send news\"\nclick button \"About\"\nclick \"OK\"\nclick #65554\nclick #65550\ntype Kota\nclick \"OK\"\n").unwrap();
    let window = |disabled: &str, checkbox: &str, about: &str, edit: &str, value: &str| {
        format!(
            "window \"Sign up\" #65538{disabled}\n  drawn \"Stage 1\"{disabled}\n  drawn \"Score 5\"{disabled}\n  text \"Get news by mail.\" #65540{disabled}\n  checkbox \"Send news\" #65542{checkbox}{disabled}\n  button \"About\" #65544{about}{disabled}\n  button \"OK\" #65546{disabled}\n  edit \"\" #65550{edit} value=\"{value}\"{disabled}\n"
        )
    };
    let modal = format!("{}dialog \"About\" #65552\n  button \"OK\" #65554 [default] [focused]\n  text \"Agent test app\" #65556\n", window(" [disabled]", " [checked]", " [default]", "", ""));
    let expected = [
        format!("{}.\n", window("", "", "", "", "")),
        format!("{}.\n", window("", " [focused]", "", "", "")),
        format!("{}.\n", window("", " [checked] [focused]", "", "", "")),
        format!("{modal}.\n"),
        "error: \"OK\" に合う部品が複数ある: #65546 #65554\n.\n".to_owned(),
    ];
    assert!(stdout.starts_with(&expected.concat()), "{stdout}");
    assert!(stdout.contains("edit \"\" #65550 value=\"Kota\" [focused]\n"), "{stdout}");
    assert_eq!(stderr, "stage\r\nnews on\r\nabout\r\nabout closed\r\nname=Kota\r\nok\r\n");
}

/// `sake agent` の `menu` はメニューの項目を名前で選ぶ。行の項目、下の一覧の中の項目、区切りを越えた先の項目に届き、
/// 灰色の項目は選ばず、開いたメニューは開いたままで、次の命令はその中から選ぶ。
#[test]
fn the_agent_chooses_menu_items_by_name() {
    let (stdout, stderr) = agent_answers("agentmenu", sake_testkit::AGENTMENU, "menu \"Go\"\nmenu \"File\" \"New\"\nmenu \"File\" \"Recent\" \"b.txt\"\nmenu \"File\" \"Gray\"\nmenu \"New\"\nmenu \"File\"\nmenu \"Recent\"\nmenu \"a.txt\"\nmenu \"File\" \"Exit\"\n").unwrap();
    assert!(stdout.contains("error: \"Gray\" は使えない状態\n.\n"), "{stdout}");
    assert!(stdout.contains("undrawn-menu \"\""), "{stdout}");
    assert_eq!(stderr, "go\r\nnew\r\nb.txt\r\nnew\r\na.txt\r\nexit\r\n", "{stdout}");
}

/// `sake agent` の画面の木は、選ぶ欄の一覧の項目を名前と選びで書く。
#[test]
fn the_agent_reads_combo_box_choices() {
    let (stdout, stderr) = agent_answers("agentlist", sake_testkit::AGENTLIST, "tree\nclick button \"Close\"\n").unwrap();
    for line in ["listitem \"Red\"", "listitem \"Blue\""] {
        assert!(stdout.contains(line), "{line}: {stdout}");
    }
    assert!(stdout.lines().any(|line| line.contains("listitem \"Green\"") && line.contains("[selected]")), "{stdout}");
    assert_eq!(stderr, "close\r\n", "{stdout}");
}

/// 音声のゲストのスピーカーを無くす互換設定 (sake::compat の形)。
fn audio_profile() -> String {
    let sha: String = Sha256::digest(AUDIO).iter().fold(String::new(), |mut text, byte| { text.push_str(&format!("{byte:02x}")); text });
    format!("# 試験\n[target]\ntitle = \"音声のゲスト\"\nsha256 = \"{sha}\"\n\n[[workaround]]\nsetting = \"speakers\"\nvalue = \"none\"\nreason = \"r\"\ncondition = \"c\"\nverified = \"v\"\n")
}

/// `sake run --compat` は対象にだけ当て、違う実行ファイルには当てずに止める。
#[test]
fn the_command_applies_profiles_only_to_their_target() {
    let dir = sake_harness::Scratch::new("compat").unwrap();
    dir.write(&[("audio.exe", AUDIO), ("other.exe", &[AUDIO, b"x"].concat()), ("audio.compat", audio_profile().as_bytes())]).unwrap();
    let sake = |exe: &str, extra: &[&str]| Command::new(env!("CARGO_BIN_EXE_sake")).arg("run").arg(dir.join(exe)).arg("--compat").arg(dir.join("audio.compat")).args(extra).output().unwrap();
    let applied = sake("audio.exe", &[]);
    let direct = Command::new(env!("CARGO_BIN_EXE_sake")).arg("run").arg(dir.join("audio.exe")).args(["--speakers", "none"]).output().unwrap();
    let other = sake("other.exe", &[]);
    let both = sake("audio.exe", &["--speakers", "virtual"]);
    drop(dir);
    assert_eq!(applied.stdout, direct.stdout);
    assert_eq!(applied.status.code(), Some(i32::try_from(AUDIO_EXIT).unwrap()));
    assert_eq!(other.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&other.stderr).contains("対象 (sha256) と違う"));
    assert_eq!(both.status.code(), Some(2));
}

/// `--stdin` のファイルと sake の標準入力 (`-`)、`--` の後の引数が、どれも Windows 実機のパイプと引数のとおりにゲストへ渡る。
#[test]
fn the_command_passes_arguments_and_standard_input() {
    let guest = GUESTS.iter().find(|guest| guest.name == "stdinpipe").unwrap();
    let dir = sake_harness::Scratch::new("stdin").unwrap();
    let (exe, input) = (dir.join(guest.file), dir.join("in.txt"));
    let content = guest.stdin.unwrap();
    std::fs::write(&exe, guest.exe).unwrap();
    std::fs::write(&input, content).unwrap();
    let run = |from: &std::ffi::OsStr| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_sake"))
            .arg("run").arg(&exe).arg("--stdin").arg(from).arg("--").args(guest.arguments)
            .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        // ファイルから読む実行は sake の標準入力を読まない。
        if from == "-" {
            child.stdin.take().unwrap().write_all(content.as_bytes()).unwrap();
        }
        let output = child.wait_with_output().unwrap();
        assert_eq!(String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(guest.golden.unwrap()));
        assert_eq!(output.status.code(), Some(i32::try_from(guest.exit).unwrap()));
    };
    run(input.as_os_str());
    run("-".as_ref());
    exits(&["run".as_ref(), exe.as_os_str(), "--stdin".as_ref()], 2).unwrap();
    exits(&["run".as_ref(), exe.as_os_str(), "--stdin".as_ref(), dir.join("nothing").as_os_str()], 2).unwrap();
}

/// Mac のコマンドに引数が渡り、出力と終わり方がこのコマンドのものになる。
#[test]
fn a_mac_command_runs_with_its_arguments() {
    let dir = sake_harness::Scratch::new("mac").unwrap();
    let place = |name: &str, code: &[u8]| {
        let path = dir.join(name);
        std::fs::write(&path, sake_testkit::mac::program(code, &[]).unwrap()).unwrap();
        path.into_os_string()
    };
    // write(1, argv[1], 3); write(2, argv[1], 1); exit(argc)
    let hello = place("hello", &[
        0x48, 0x8B, 0x74, 0x24, 0x10, 0xBF, 1, 0, 0, 0, 0xBA, 3, 0, 0, 0, 0xB8, 4, 0, 0, 2, 0x0F, 5, // 標準出力
        0xBF, 2, 0, 0, 0, 0xBA, 1, 0, 0, 0, 0xB8, 4, 0, 0, 2, 0x0F, 5, // 標準エラー出力
        0x8B, 0x3C, 0x24, 0xB8, 1, 0, 0, 2, 0x0F, 5,
    ]);
    let output = exits(&["mac".as_ref(), &hello, "abc".as_ref(), "--steps".as_ref()], 3).unwrap();
    assert_eq!((output.stdout.as_slice(), output.stderr.as_slice()), (b"abc".as_slice(), b"a".as_slice()));
    // ud2 は SIGILL (4)
    exits(&["mac".as_ref(), &place("trap", &[0x0F, 0x0B])], 132).unwrap();
    // jmp .
    let turn = place("turn", &[0xEB, 0xFE]);
    let output = exits(&["mac".as_ref(), "--steps".as_ref(), "50".as_ref(), &turn], 125).unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stderr), "sake: Aborted(StepLimit) (50 命令)\n");
    exits(&["mac".as_ref(), "--steps".as_ref(), "many".as_ref(), &turn], 2).unwrap();
    exits(&["mac".as_ref()], 2).unwrap();
    exits(&["mac".as_ref(), dir.join("nothing").as_os_str()], 2).unwrap();
}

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
fn given_input(args: &[&std::ffi::OsStr], reader: Reader) -> std::io::Result<std::process::Output> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_sake")).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    if matches!(reader, Reader::Left) {
        drop(child.stdout.take());
    }
    if let Some(mut input) = child.stdin.take() {
        input.write_all(b"input")?;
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
        let output = given_input(args, Reader::Left).unwrap();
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
        let output = given_input(&args, Reader::Stays).unwrap();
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

/// Linux の ELF の `sake agent` は、sake の X サーバーが作る画面の木を返し、名指しした欄に打ってボタンを押す。
#[test]
fn the_agent_drives_a_linux_gui_program() {
    let dir = sake_harness::Scratch::new("agent-linux").unwrap();
    std::fs::write(dir.join("xwindow"), sake_testkit::linux::XWINDOW).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_sake"))
        .arg("agent").arg(dir.join("xwindow"))
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(b"click \"Name\"\ntype Kota\nclick button \"Greet\"\nclick button \"Quit\"\n").unwrap();
    let output = child.wait_with_output().unwrap();
    drop(dir);
    let window = |greeting: &str, value: &str| {
        format!("window \"X greeting\" #2097153\n  drawn \"Name:\"\n{greeting}  pane \"Name\" #2097154\n{value}  button \"Greet\" #2097155\n  button \"Quit\" #2097156\n.\n")
    };
    let typed = "    drawn \"Kota\"\n";
    let expected = [window("", ""), window("", ""), window("", typed), window("  drawn \"hello Kota\"\n", typed), "exited 42\n.\n".to_owned()];
    assert_eq!(String::from_utf8_lossy(&output.stdout), expected.concat());
    assert_eq!(String::from_utf8_lossy(&output.stderr), "hello Kota\n");
    assert_eq!(output.status.code(), Some(42));
}

/// `sake linux --mount` はホストのディレクトリをゲストの木に写し、中のシンボリックリンクはリンクのままにする。根に写した
/// ディレクトリの中のリンクを、PT_INTERP の指す動的リンカの名前にして動かす。
#[cfg(unix)]
#[test]
fn a_mounted_directory_supplies_the_dynamic_loader() {
    let dir = sake_harness::Scratch::new("mount").unwrap();
    let root = dir.join("root");
    std::fs::create_dir_all(root.join("loaders")).unwrap();
    std::fs::write(root.join("loaders/real"), sake_testkit::linux::LOADER).unwrap();
    // (PT_INTERP の名前は根の直下の一つの名前)
    let name = sake_testkit::linux::LOADER_PLACE.trim_start_matches('/');
    std::os::unix::fs::symlink("loaders/real", root.join(name)).unwrap();
    std::fs::write(dir.join("dynamic"), sake_testkit::linux::DYNAMIC).unwrap();
    let mut mount = std::ffi::OsString::from("/=");
    mount.push(&root);
    let output = sake(&["linux".as_ref(), "--mount".as_ref(), &mount, dir.join("dynamic").as_os_str()]).unwrap();
    let without = sake(&["linux".as_ref(), dir.join("dynamic").as_os_str()]).unwrap();
    drop(dir);
    assert_eq!(output.status.code(), Some(42), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(String::from_utf8_lossy(&output.stdout).contains("image 56555000\n"));
    // 動的リンカが無ければ、始められない。
    assert_eq!(without.status.code(), Some(125));
}

/// Linux の ELF の `sake agent` にも `--mount` でホストのものを渡せる。
#[test]
fn the_agent_mounts_the_dynamic_loader() {
    let dir = sake_harness::Scratch::new("agent-mount").unwrap();
    std::fs::write(dir.join("loader"), sake_testkit::linux::LOADER).unwrap();
    std::fs::write(dir.join("dynamic"), sake_testkit::linux::DYNAMIC).unwrap();
    let mut mount = std::ffi::OsString::from(format!("{}=", sake_testkit::linux::LOADER_PLACE));
    mount.push(dir.join("loader"));
    let output = sake(&["agent".as_ref(), dir.join("dynamic").as_os_str(), "--mount".as_ref(), &mount]).unwrap();
    drop(dir);
    assert_eq!(output.status.code(), Some(42), "{}", String::from_utf8_lossy(&output.stderr));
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
    let mut args: Vec<std::ffi::OsString> = vec!["pipe".into(), linux.clone(), "--".into(), "gui".into()];
    for command in ["set edit \"\"", "click button \"Convert\"", "read #4"] {
        args.extend(["-c".into(), command.into()]);
    }
    args.extend([app, "--".into(), linux]);
    let mut child = Command::new(env!("CARGO_BIN_EXE_sake")).args(&args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(b"hello\nsake pipe").unwrap();
    let output = child.wait_with_output().unwrap();
    drop(dir);
    let said = String::from_utf8_lossy(&output.stderr);
    assert_eq!((output.status.code(), String::from_utf8_lossy(&output.stdout).as_ref()), (Some(0), "HELLO\nSAKE PIPE\n"), "{said}");
}

/// `sake run` のゲストは、機械の外の相手と TCP と UDP で本当に話す。相手はこのプロセスが、この機械の外向きの番地で待つ。
#[test]
fn run_talks_to_a_server_outside() {
    // (経路を引くだけで、何も送らない。文書用の番地 192.0.2.1 は既定の経路に乗る)
    let route = UdpSocket::bind("0.0.0.0:0").unwrap();
    route.connect("192.0.2.1:9").unwrap();
    let address = route.local_addr().unwrap().ip();
    let stream = TcpListener::bind((address, 0)).unwrap();
    let datagram = UdpSocket::bind((address, 0)).unwrap();
    let ports = [stream.local_addr().unwrap().port(), datagram.local_addr().unwrap().port()];
    let server = std::thread::spawn(move || {
        let (mut peer, _) = stream.accept().unwrap();
        let mut asked = Vec::new();
        peer.read_to_end(&mut asked).unwrap();
        peer.write_all(b"pong").unwrap();
        drop(peer);
        let mut letter = [0; 64];
        let (length, from) = datagram.recv_from(&mut letter).unwrap();
        datagram.send_to(b"answer", from).unwrap();
        (asked, letter[..length].to_vec())
    });
    let dir = sake_harness::Scratch::new("outside").unwrap();
    std::fs::write(dir.join("winfetch.exe"), sake_testkit::WINFETCH).unwrap();
    let [address, tcp, udp] = [address.to_string(), ports[0].to_string(), ports[1].to_string()];
    let exe = dir.join("winfetch.exe");
    let out = exits(&["run".as_ref(), exe.as_os_str(), "--".as_ref(), address.as_ref(), tcp.as_ref(), udp.as_ref()], 0).unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout).replace('\r', "");
    assert_eq!(stdout, "getaddrinfo=0\nconnect=0\nsend=5\nshutdown=0\nstream pong\nsendto=8\nrecvfrom=6\ndatagram answer\n", "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(server.join().unwrap(), (b"ping\n".to_vec(), b"question".to_vec()));
}
