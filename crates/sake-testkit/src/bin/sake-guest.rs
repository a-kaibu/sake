//! ゲストの実行ファイルと、ゲストが読むデータを `<ディレクトリ>` へ書き出す。
//! CI の Windows のジョブが、同じ実行ファイルを実機で動かすために使う。

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let Some(dir) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("使い方: sake-guest <ディレクトリ>");
        return ExitCode::from(2);
    };
    let files: [(&str, &[u8]); 3] = [
        ("headless.exe", sake_testkit::HEADLESS),
        ("exit_during_read.exe", sake_testkit::EXIT_DURING_READ),
        ("data.txt", sake_testkit::HEADLESS_DATA),
    ];
    let written = std::fs::create_dir_all(&dir).and_then(|()| files.iter().try_for_each(|(name, bytes)| std::fs::write(dir.join(name), bytes)));
    match written {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("sake-guest: {}: {error}", dir.display());
            ExitCode::FAILURE
        }
    }
}
