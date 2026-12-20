//! `cargo run -q -p sake-lint` で、リポジトリ全体を規則に照らして確かめる。
//! `--list` で規則の一覧を出す。`architecture-doc` で docs/architecture.md の依存の表を architecture.toml から書き直す。`break <規則> <番号>` で規則の壊し方を作業ツリーへ書く。

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    // `std::env::args` は UTF-8 でない引数で panic する (clippy.toml の disallowed-methods)。
    let Ok(args) = std::env::args_os().map(std::ffi::OsString::into_string).collect::<Result<Vec<String>, _>>() else {
        eprintln!("sake-lint: 引数が UTF-8 でない");
        return ExitCode::FAILURE;
    };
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
    // `flux-pending`: 篩型の注釈の無い関数を台帳 (docs/flux-pending.txt) の行の形で出す。
    if let [_, command] = args.as_slice()
        && command == "flux-pending"
    {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let Ok(repo) = sake_lint::Repo::load(&root) else { return ExitCode::FAILURE };
        for row in sake_lint::flux_pending(&repo) {
            println!("{row}");
        }
        return ExitCode::SUCCESS;
    }
    // `silent-fallbacks`: 変換の失敗を別の値で読み替える所のファイルごとの数を、台帳 (docs/silent-fallbacks.tsv) の行の形で出す。
    if let [_, command] = args.as_slice()
        && command == "silent-fallbacks"
    {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let Ok(repo) = sake_lint::Repo::load(&root) else { return ExitCode::FAILURE };
        for (path, count) in sake_lint::silent_fallback_rows(&repo) {
            println!("{path}\t{count}");
        }
        return ExitCode::SUCCESS;
    }
    // `architecture-doc`: docs/architecture.md の依存の表を architecture.toml から書き直す。
    if let [_, command] = args.as_slice()
        && command == "architecture-doc"
    {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let Ok(repo) = sake_lint::Repo::load(&root) else { return ExitCode::FAILURE };
        let Some(text) = sake_lint::architecture_doc(&repo) else {
            eprintln!("docs/architecture.md に依存の表の印が無いか、architecture.toml を読めない");
            return ExitCode::FAILURE;
        };
        if let Err(error) = std::fs::write(root.join("docs/architecture.md"), text) {
            eprintln!("docs/architecture.md を書けない: {error}");
            return ExitCode::FAILURE;
        }
        return ExitCode::SUCCESS;
    }
    // `break <規則> <番号>`: 規則の壊し方を作業ツリーへ書く (Pin を試験へ移す前に、試験が落ちることを確かめる)。
    if let [_, command, id, index] = args.as_slice()
        && command == "break"
    {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let Ok(repo) = sake_lint::Repo::load(&root) else { return ExitCode::FAILURE };
        let Some(changed) = index.parse().ok().and_then(|index| sake_lint::breakage(&repo, id, index)) else {
            eprintln!("規則 {id} に壊し方 {index} が無い");
            return ExitCode::FAILURE;
        };
        for (path, text) in changed {
            let target = root.join(&path);
            let written = match text {
                Some(text) => std::fs::write(&target, text),
                None => std::fs::remove_file(&target),
            };
            if let Err(error) = written {
                eprintln!("{path} を書けない: {error}");
                return ExitCode::FAILURE;
            }
            println!("{path}");
        }
        return ExitCode::SUCCESS;
    }
    if args.iter().any(|arg| arg == "--list") {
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
