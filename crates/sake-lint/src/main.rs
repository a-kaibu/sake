//! `cargo run -q -p sake-lint` で、リポジトリ全体を規則に照らす。`--list` で規則の一覧を出す。

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    if std::env::args_os().any(|arg| arg == "--list") {
        for rule in sake_lint::RULES {
            println!("{:<18} {}", rule.id, rule.about);
        }
        return ExitCode::SUCCESS;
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
