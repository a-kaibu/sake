//! sake のコマンド: OS の機能を使うホストの上で、縦断シナリオが Windows 実機と同じ結果になり、実行を
//! 記録・再生・縮小し (`--fonts` の機械のフォントも実行するものの一部)、`--bench` でクリックを待つゲストを進め、`--compat` で互換設定を対象にだけ当てる。
//! 標準出力はプロセスの標準出力へ書くので、`sake` コマンドとして動かして確かめる。

mod common;
#[path = "common/run.rs"]
mod run;
use common::fonts_in;
use run::{exits, sake};
use std::io::Write;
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

/// `sake mac --mount` はホストのファイルを、ゲストの作業ディレクトリから読める所に写す。
#[test]
fn a_mac_command_reads_what_was_mounted() {
    let dir = sake_harness::Scratch::new("mac-mount").unwrap();
    // open("d"); read(3, rsp, 8); write(1, rsp, 読んだ長さ); exit(0)
    let code = [
        0xB8, 0x05, 0x00, 0x00, 0x02, 0x48, 0x8D, 0x3D, 0x33, 0x00, 0x00, 0x00, 0x31, 0xF6, 0x0F, 0x05, 0x89, 0xC7, 0x48, 0x83, 0xEC, 0x10, 0x48, 0x89, 0xE6, 0xBA, 0x08, 0x00, 0x00, 0x00, 0xB8, 0x03, 0x00, 0x00, 0x02, 0x0F, 0x05, 0x89, 0xC2, 0xBF, 0x01, 0x00, 0x00, 0x00, 0x48, 0x89, 0xE6, 0xB8, 0x04, 0x00, 0x00, 0x02, 0x0F, 0x05, 0x31, 0xFF, 0xB8, 0x01, 0x00, 0x00, 0x02, 0x0F, 0x05, 0x64, 0x00,
    ];
    std::fs::write(dir.join("cat"), sake_testkit::mac::program(&code, &[]).unwrap()).unwrap();
    std::fs::write(dir.join("data"), b"sake\n").unwrap();
    let mut mount = std::ffi::OsString::from("/Users/sake/d=");
    mount.push(dir.join("data"));
    let output = exits(&["mac".as_ref(), "--mount".as_ref(), &mount, dir.join("cat").as_os_str()], 0).unwrap();
    assert_eq!(output.stdout, b"sake\n");
    exits(&["mac".as_ref(), "--mount".as_ref(), "relative=x".as_ref(), dir.join("cat").as_os_str()], 2).unwrap();
    exits(&["mac".as_ref(), "--mount".as_ref()], 2).unwrap();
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
    let server = sake_testkit::outside::answer_winfetch(stream, datagram);
    let dir = sake_harness::Scratch::new("outside").unwrap();
    std::fs::write(dir.join("winfetch.exe"), sake_testkit::WINFETCH).unwrap();
    let [address, tcp, udp] = [address.to_string(), ports[0].to_string(), ports[1].to_string()];
    let exe = dir.join("winfetch.exe");
    let out = exits(&["run".as_ref(), exe.as_os_str(), "--".as_ref(), address.as_ref(), tcp.as_ref(), udp.as_ref()], 0).unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout).replace('\r', "");
    assert_eq!(stdout, sake_testkit::outside::WINFETCH_SAID, "{}", String::from_utf8_lossy(&out.stderr));
    let (asked, letter) = server.join().unwrap().unwrap();
    assert_eq!((asked.as_slice(), letter.as_slice()), sake_testkit::outside::WINFETCH_ASKED);
}
