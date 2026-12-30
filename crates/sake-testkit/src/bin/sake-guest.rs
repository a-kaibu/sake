//! ゲストの実行ファイル (guest/guests.toml の全て) と、ゲストが読むデータと標準入力の中身 (<名前>.stdin) を `<ディレクトリ>` へ書き出す。
//! 性能のゲート (`sake-ci bench`) が動かすゲストに使う。週次の fuzz は、
//! 関数を呼ぶ作った実行ファイル (`synth.exe`) と合わせて PE の対象の種にする。
//! `--browser` を付けると、ブラウザの照合用の 3 OS の小さな組だけを書き出す。

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use sake_testkit::synth;

/// 書き出す DLL とデータ (ゲストの実行ファイル [`sake_testkit::GUESTS`] と、作った `synth.exe` の他)。
const FILES: [(&str, &[u8]); 4] = [
    ("dllbase.dll", sake_testkit::DLLBASE),
    ("capture_owner_image.dll", sake_testkit::CAPTURE_OWNER_IMAGE),
    ("dllmod.dll", sake_testkit::DLLMOD),
    ("data.txt", sake_testkit::HEADLESS_DATA),
];

/// node/browser/check.mjs が使うファイル。Mac の期待値も実行ファイルと同じ組から取る。
fn browser(dir: &Path) -> std::io::Result<()> {
    use sake_testkit::{linux, mac};
    let (_, plain, answer) = mac::files().map_err(std::io::Error::other)?
        .into_iter().find(|(name, _, _)| *name == "plain").ok_or_else(|| std::io::Error::other("Mac の plain が無い"))?;
    std::fs::create_dir_all(dir)?;
    for (name, bytes) in [
        ("data.txt", sake_testkit::HEADLESS_DATA),
        ("headless.exe", sake_testkit::HEADLESS),
        ("headless.golden", sake_testkit::HEADLESS_GOLDEN),
        ("compute.exe", sake_testkit::COMPUTE),
        ("compute.golden", sake_testkit::COMPUTE_GOLDEN),
        ("echo.elf", linux::ECHO),
        ("arm64-cat.elf", linux::arm64::CAT),
        ("plain.macho", plain.as_slice()),
        ("plain.answer", answer.as_bytes()),
    ] {
        std::fs::write(dir.join(name), bytes)?;
    }
    Ok(())
}

fn standard(dir: &Path) -> std::io::Result<()> {
    let synth = synth::program(
        &[
            synth::Call { dll: synth::Dll::Kernel32, function: "SetLastError", args: vec![synth::Arg::Value(7)] },
            synth::Call { dll: synth::Dll::Kernel32, function: "VirtualAlloc", args: [0, 0x1000, 0x3000, 4].map(synth::Arg::Value).to_vec() },
            synth::Call { dll: synth::Dll::Kernel32, function: "GetLastError", args: Vec::new() },
        ],
        b"C:\\data.txt\0",
    );
    std::fs::create_dir_all(dir)
        .and_then(|()| FILES.iter().try_for_each(|(name, bytes)| std::fs::write(dir.join(name), bytes)))
        .and_then(|()| sake_testkit::GUESTS.iter().try_for_each(|guest| std::fs::write(dir.join(format!("{}.exe", guest.name)), guest.exe)))
        .and_then(|()| {
            let mut given = sake_testkit::GUESTS.iter().filter_map(|guest| guest.stdin.map(|text| (guest.name, text)));
            given.try_for_each(|(name, text)| std::fs::write(dir.join(format!("{name}.stdin")), text))
        })
        .and_then(|()| std::fs::write(dir.join("synth.exe"), &synth))
}

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let Some(first) = args.next() else {
        eprintln!("使い方: sake-guest <ディレクトリ> [--browser]");
        return ExitCode::from(2);
    };
    if first.as_encoded_bytes().starts_with(b"-") {
        eprintln!("sake-guest: 知らない選択肢: {}", first.display());
        return ExitCode::from(2);
    }
    let dir = PathBuf::from(first);
    let written = match args.next() {
        None => standard(&dir),
        Some(option) if option == "--browser" && args.next().is_none() => browser(&dir),
        Some(_) => {
            eprintln!("使い方: sake-guest <ディレクトリ> [--browser]");
            return ExitCode::from(2);
        }
    };
    match written {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("sake-guest: {}: {error}", dir.display());
            ExitCode::FAILURE
        }
    }
}
