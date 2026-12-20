//! `cargo run -q -p sake-lint` で、リポジトリ全体を規則に照らして確かめる。
//! `--list` で規則の一覧を出す。

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    // `facts <ファイル>`: 契約を書くための下調べ (本体が書き込みうる場所、失敗で抜ける位置)。
    if let [_, command, path] = args.as_slice()
        && command == "facts"
    {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let Ok(repo) = sake_lint::Repo::load(&root) else { return ExitCode::FAILURE };
        for line in sake_lint::facts(&repo, path) {
            println!("{line}");
        }
        return ExitCode::SUCCESS;
    }
    if let [_, command] = args.as_slice()
        && command == "silent-fallbacks"
    {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let Ok(repo) = sake_lint::Repo::load(&root) else { return ExitCode::FAILURE };
        print!("{}", sake_lint::listing(&repo));
        return ExitCode::SUCCESS;
    }
    if std::env::args().any(|arg| arg == "--list") {
        for rule in sake_lint::RULES {
            println!("{:<22} {}", rule.id, rule.about);
        }
        return ExitCode::SUCCESS;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let repo = match sake_lint::Repo::load(&root) {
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
    if findings.is_empty() {
        println!("sake-lint: {} 個の規則、違反なし", sake_lint::RULES.len());
        ExitCode::SUCCESS
    } else {
        eprintln!("sake-lint: {} 件の違反", findings.len());
        ExitCode::FAILURE
    }
}
