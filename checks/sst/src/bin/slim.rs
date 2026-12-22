//! 記録のディレクトリを、比べるのに要る塊だけ、`every` 個ごとに一つの記録だけにして写す (build.sh が使う)。

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [from, to, every] = args.as_slice() else {
        eprintln!("使い方: slim 記録のディレクトリ 書き出し先 間隔");
        return ExitCode::FAILURE;
    };
    let done = match every.to_str().and_then(|every| every.parse().ok()) {
        Some(every) => sst::records::slim(Path::new(from), Path::new(to), every),
        None => Err(format!("間隔が数でない: {}", every.display())),
    };
    match done {
        Ok(files) => {
            println!("{files} 個のファイルを {} へ書いた", to.display());
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}
