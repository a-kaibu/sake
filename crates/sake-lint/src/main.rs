//! `cargo run -q -p sake-lint` で、リポジトリ全体を規則に照らす。`--list` で規則の一覧を出す。`strip ファイル...` は
//! 何も言わない契約の行を消して書き戻す (規則 contract-filler)。

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    if std::env::args_os().any(|arg| arg == "--list") {
        for rule in sake_lint::RULES {
            println!("{:<18} {}", rule.id, rule.about);
        }
        return ExitCode::SUCCESS;
    }
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|arg| arg == "strip") {
        return match args.try_for_each(|path| strip(Path::new(&path))) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("決まり文句を消せない: {error}");
                ExitCode::FAILURE
            }
        };
    }
    let repo = match sake_lint::Repo::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")) {
        Ok(repo) => repo,
        Err(error) => {
            eprintln!("リポジトリを読めない: {error}");
            return ExitCode::FAILURE;
        }
    };
    let findings = sake_lint::run(&repo);
    for finding in &findings {
        eprintln!("{}:{}: [{}] {}", finding.path, finding.line, finding.rule, finding.message);
    }
    if findings.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

/// ファイル `path` の決まり文句を消して書き戻す。
fn strip(path: &Path) -> std::io::Result<()> {
    match sake_lint::strip(&std::fs::read_to_string(path)?) {
        Some((text, _)) => std::fs::write(path, text),
        None => Ok(()),
    }
}
