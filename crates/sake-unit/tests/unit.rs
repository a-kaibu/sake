//! crate sake の単体試験を、一度だけ作った sake のライブラリから走らせる試験の実行ファイル。
//!
//! nextest が呼ぶ形だけを受け取る: `--list --format terse` (`--ignored` なら外した試験だけ、sake には無い) と、`名前 --exact`。
//! 試験は feature `linked` のときだけ入る: ワークスペースの全てを作るとき (clippy・毎朝の run) の sake は、試験の無い製品の形のまま。

fn main() -> std::process::ExitCode {
    match std::env::args_os().skip(1).map(std::ffi::OsString::into_string).collect::<Result<Vec<String>, _>>() {
        Ok(args) => runner::main(&args),
        Err(raw) => {
            eprintln!("引数 {} が UTF-8 でない", raw.display());
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(feature = "linked"))]
mod runner {
    use std::process::ExitCode;

    /// 試験は一つも無い。
    pub(super) fn main(args: &[String]) -> ExitCode {
        if args.iter().any(|arg| arg == "--list") { ExitCode::SUCCESS } else { ExitCode::FAILURE }
    }
}

#[cfg(feature = "linked")]
mod runner {
    use sake::unit::{UNITS, Unit};
    use std::process::ExitCode;

    /// 試験の実行ファイルの中での名前 (crate の名前を除いた道筋)。
    fn name(unit: &Unit) -> String {
        let module = unit.module.split_once("::").map_or("", |(_, inside)| inside);
        format!("{module}::{}", unit.name)
    }

    /// 一覧を書くか、名前の合う一つを走らせる。
    pub(super) fn main(args: &[String]) -> ExitCode {
        let given = |flag: &str| args.iter().any(|arg| arg == flag);
        if given("--list") {
            if !given("--ignored") {
                for unit in UNITS {
                    println!("{}: test", name(unit));
                }
            }
            return ExitCode::SUCCESS;
        }
        let Some(unit) = UNITS.iter().find(|unit| given(&name(unit))) else {
            eprintln!("単体試験 {args:?} が無い");
            return ExitCode::FAILURE;
        };
        // rustc の試験の実行ファイルと同じ大きさのスタックで走らせる。
        match std::thread::Builder::new().name(name(unit)).spawn(unit.run).map(std::thread::JoinHandle::join) {
            Ok(Ok(true)) => ExitCode::SUCCESS,
            Ok(Ok(false) | Err(_)) | Err(_) => ExitCode::FAILURE,
        }
    }
}
