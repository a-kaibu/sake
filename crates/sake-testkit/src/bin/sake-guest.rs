//! ゲストの実行ファイル (guest/guests.toml の全て) と、ゲストが読むデータと標準入力の中身 (<名前>.stdin) を `<ディレクトリ>` へ書き出す。
//! 性能のゲート (scripts/ci/bench.sh) が動かすゲストに使う。週次の fuzz は、
//! 関数を呼ぶ作った実行ファイル (`synth.exe`) と合わせて PE の対象の種にする。

use std::path::PathBuf;
use std::process::ExitCode;

use sake_testkit::synth;

/// 書き出す DLL とデータ (ゲストの実行ファイル [`sake_testkit::GUESTS`] と、作った `synth.exe` の他)。
const FILES: [(&str, &[u8]); 4] = [
    ("dllbase.dll", sake_testkit::DLLBASE),
    ("capture_owner_image.dll", sake_testkit::CAPTURE_OWNER_IMAGE),
    ("dllmod.dll", sake_testkit::DLLMOD),
    ("data.txt", sake_testkit::HEADLESS_DATA),
];

fn main() -> ExitCode {
    let Some(first) = std::env::args_os().nth(1) else {
        eprintln!("使い方: sake-guest <ディレクトリ>");
        return ExitCode::from(2);
    };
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
