//! ゲストの実行ファイル (guest/guests.toml の全て) と、ゲストが読むデータと標準入力の中身 (<名前>.stdin) を `<ディレクトリ>` へ書き出す。
//! `--list <名前>...` は、そのゲスト (`ALL` は全て) を確かめるために CI の Windows 実機で動かすゲストの表を標準出力へ書く
//! (scripts/ci/windows.sh が読む)。`--near <名前>...` は、前に動かすゲストを初めの入力だけにした表を書く。
//! CI の Windows のジョブが、同じ実行ファイルを実機で動かすために使う。週次の fuzz は、
//! 関数を呼ぶ作った実行ファイル (`synth.exe`) と合わせて PE の対象の種にする。

use std::path::PathBuf;
use std::process::ExitCode;

use sake_testkit::{Before, synth};

/// 書き出す DLL とデータ (ゲストの実行ファイル [`sake_testkit::GUESTS`] と、作った `synth.exe` の他)。
const FILES: [(&str, &[u8]); 4] = [
    ("dllbase.dll", sake_testkit::DLLBASE),
    ("capture_owner_image.dll", sake_testkit::CAPTURE_OWNER_IMAGE),
    ("dllmod.dll", sake_testkit::DLLMOD),
    ("data.txt", sake_testkit::HEADLESS_DATA),
];

/// `chosen` を確かめるために CI の Windows 実機で動かすゲスト ([`sake_testkit::native_run`]) を一行ずつ書く: 名前、実行ファイルの名前、
/// 終了コード、sake (実ホスト) の ANSI コードページ、標準エラーを比べるか (`stderr` か `-`)、
/// sake (実ホスト) も動かして比べるか (`sake` か、実機で測った表だけのゲストは `-`)、コマンド行の引数 (0x1F で区切る。無ければ `-`)。
fn list(chosen: &[&str], before: Before) {
    let all: Vec<&str> = sake_testkit::GUESTS.iter().map(|guest| guest.name).collect();
    for guest in sake_testkit::native_run(&sake_testkit::GUESTS, if chosen == ["ALL"] { &all } else { chosen }, before) {
        let stderr = if guest.stderr.is_some() { "stderr" } else { "-" };
        let sake = if guest.sake { "sake" } else { "-" };
        let arguments = if guest.arguments.is_empty() { "-".to_owned() } else { guest.arguments.join("\u{1f}") };
        println!("{}\t{}\t{}\t{}\t{stderr}\t{sake}\t{arguments}", guest.name, guest.file, guest.exit, guest.codepage);
    }
}

fn main() -> ExitCode {
    let Some(first) = std::env::args_os().nth(1) else {
        eprintln!("使い方: sake-guest <ディレクトリ> | sake-guest --list ALL | sake-guest --list <名前>... | sake-guest --near <名前>...");
        return ExitCode::from(2);
    };
    let before = match first.to_str() {
        Some("--list") => Some(Before::All),
        Some("--near") => Some(Before::Input),
        _ => None,
    };
    if let Some(before) = before {
        let Ok(names) = std::env::args_os().skip(2).map(std::ffi::OsString::into_string).collect::<Result<Vec<_>, _>>() else {
            eprintln!("sake-guest: ゲストの名前が UTF-8 でない");
            return ExitCode::from(2);
        };
        list(&names.iter().map(String::as_str).collect::<Vec<_>>(), before);
        return ExitCode::SUCCESS;
    }
    if first.as_encoded_bytes().starts_with(b"-") {
        eprintln!("sake-guest: 知らない選択肢: {}", first.display());
        return ExitCode::from(2);
    }
    let dir = PathBuf::from(first);
    let synth = synth::program(
        &[
            synth::Call { dll: synth::Dll::Kernel32, function: "SetLastError", args: vec![synth::Arg::Value(7)] },
            synth::Call { dll: synth::Dll::Kernel32, function: "VirtualAlloc", args: [0, 0x1000, 0x3000, 4].map(synth::Arg::Value).to_vec() },
            synth::Call { dll: synth::Dll::Kernel32, function: "GetLastError", args: Vec::new() },
        ],
        b"C:\\data.txt\0",
    );
    let written = std::fs::create_dir_all(&dir)
        .and_then(|()| FILES.iter().try_for_each(|(name, bytes)| std::fs::write(dir.join(name), bytes)))
        .and_then(|()| sake_testkit::GUESTS.iter().try_for_each(|guest| std::fs::write(dir.join(format!("{}.exe", guest.name)), guest.exe)))
        .and_then(|()| {
            let mut given = sake_testkit::GUESTS.iter().filter_map(|guest| guest.stdin.map(|text| (guest.name, text)));
            given.try_for_each(|(name, text)| std::fs::write(dir.join(format!("{name}.stdin")), text))
        })
        .and_then(|()| std::fs::write(dir.join("synth.exe"), &synth));
    match written {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("sake-guest: {}: {error}", dir.display());
            ExitCode::FAILURE
        }
    }
}
