//! sake のコマンド: OS の機能を使うホストの上で、縦断シナリオが Windows 実機と同じ結果になり、実行を
//! 記録・再生・縮小し (`--fonts` の機械のフォントも実行するものの一部)、`--bench` でクリックを待つゲストを進め、`--compat` で互換設定を対象にだけ当てる。
//! 標準出力はプロセスの標準出力へ書くので、`sake` コマンドとして動かして確かめる。

use std::process::Command;

use sake_testkit::{AUDIO, AUDIO_EXIT, HEADLESS, HEADLESS_DATA, HEADLESS_EXIT, HEADLESS_GOLDEN};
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
    let output = sake(&["record".as_ref(), exe.as_os_str(), recorded.as_os_str()]).unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(HEADLESS_GOLDEN));
    assert_eq!(output.status.code(), Some(i32::try_from(HEADLESS_EXIT).unwrap()));
    // 再生は実ホストのファイルを読まない。
    std::fs::remove_file(dir.join("data.txt")).unwrap();
    let replayed = sake(&["replay".as_ref(), exe.as_os_str(), recorded.as_os_str()]).unwrap();
    assert_eq!(replayed.status.code(), Some(0), "{}", String::from_utf8_lossy(&replayed.stderr));
    assert!(replayed.stdout.is_empty());
    let minimized = sake(&["minimize".as_ref(), exe.as_os_str(), recorded.as_os_str(), small.as_os_str()]).unwrap();
    assert_eq!(minimized.status.code(), Some(0), "{}", String::from_utf8_lossy(&minimized.stderr));
    let again = sake(&["replay".as_ref(), exe.as_os_str(), small.as_os_str()]).unwrap();
    assert_eq!(again.status.code(), Some(0), "{}", String::from_utf8_lossy(&again.stderr));
    let keep = |text: &str| sake(&["minimize".as_ref(), exe.as_os_str(), recorded.as_os_str(), small.as_os_str(), "--keep-output".as_ref(), text.as_ref()]).unwrap();
    let kept = keep("write.read.text=sake-wrote");
    assert_eq!(kept.status.code(), Some(0), "{}", String::from_utf8_lossy(&kept.stderr));
    assert_eq!(keep("not-in-the-output").status.code(), Some(1));
    let original = std::fs::read_to_string(&recorded).unwrap();
    let broken = original.lines().filter(|line| !line.starts_with("write ")).collect::<Vec<_>>().join("\n");
    std::fs::write(&recorded, broken).unwrap();
    let refused = sake(&["replay".as_ref(), exe.as_os_str(), recorded.as_os_str()]).unwrap();
    drop(dir);
    assert_eq!(refused.status.code(), Some(1), "{}", String::from_utf8_lossy(&refused.stderr));
}

/// `--fonts` の機械のフォントは実行するものの一部: 記録はそれを添えた実行で、再生にも同じフォントが要る。
#[test]
fn machine_fonts_are_part_of_the_recorded_program() {
    let dir = sake_harness::Scratch::new("fonts").unwrap();
    let fonts = dir.join("fonts");
    std::fs::create_dir_all(&fonts).unwrap();
    for (name, bytes) in sake_testkit::machine_fonts().unwrap() {
        std::fs::write(fonts.join(name), bytes).unwrap();
    }
    let (exe, recorded) = headless_in(&dir.join(".")).unwrap();
    let output = sake(&["record".as_ref(), exe.as_os_str(), recorded.as_os_str(), "--fonts".as_ref(), fonts.as_os_str()]).unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(HEADLESS_GOLDEN));
    assert_eq!(output.status.code(), Some(i32::try_from(HEADLESS_EXIT).unwrap()), "{}", String::from_utf8_lossy(&output.stderr));
    let with_fonts = sake(&["replay".as_ref(), exe.as_os_str(), recorded.as_os_str(), "--fonts".as_ref(), fonts.as_os_str()]).unwrap();
    assert_eq!(with_fonts.status.code(), Some(0), "{}", String::from_utf8_lossy(&with_fonts.stderr));
    // フォントを添えない再生は、記録と違う実行するもの。
    let without = sake(&["replay".as_ref(), exe.as_os_str(), recorded.as_os_str()]).unwrap();
    assert_eq!(without.status.code(), Some(1), "{}", String::from_utf8_lossy(&without.stderr));
    // フォントのファイルの無いディレクトリと、値の無い --fonts は使い方の誤り。
    let empty = sake(&["run".as_ref(), exe.as_os_str(), "--fonts".as_ref(), dir.join("none").as_os_str()]).unwrap();
    assert_eq!(empty.status.code(), Some(2));
    assert_eq!(sake(&["run".as_ref(), exe.as_os_str(), "--fonts".as_ref()]).unwrap().status.code(), Some(2));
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
    std::fs::write(dir.join("audio.exe"), AUDIO).unwrap();
    std::fs::write(dir.join("other.exe"), [AUDIO, b"x"].concat()).unwrap();
    std::fs::write(dir.join("audio.compat"), audio_profile()).unwrap();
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
