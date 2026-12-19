//! 使う人へのコマンドは一つの実行ファイル `sake` (crates/sake-cli) のサブコマンド (構造レビュー 86fb192
//! の段階 3-3)。
//!
//! 実行・記録・再生 (`sake run` など)、計測 (`sake prof`)、数のゲート (`sake bench`) が別々の実行ファイルだと、
//! 引数の読み方・ホストの組み立て・大域のアロケータ・link の形がそれぞれに書かれ、測る実行ファイルと使う
//! 実行ファイルの機械語が違ってくる。ここは実行ファイル (src/main.rs、src/bin/ の下、Cargo.toml の
//! `[[bin]]`) を持つ crate が sake-cli と、開発の道具 (規則の sake-lint、試験のゲストを作る sake-testkit)
//! だけであることを確かめる。

use crate::{Repo, Report, Rule};

/// 実行ファイルを持ってよい crate。
const ALLOWED: [&str; 3] = ["crates/sake-cli/", "crates/sake-lint/", "crates/sake-testkit/"];

/// 実行ファイルは sake-cli と開発の道具だけ。
fn one_cli(repo: &Repo, report: &mut Report) {
    let allowed = |path: &str| ALLOWED.iter().any(|root| path.starts_with(root));
    for (path, _) in repo.under("crates/", ".rs") {
        let Some(rest) = path.strip_prefix("crates/") else { continue };
        let Some((_, inner)) = rest.split_once('/') else { continue };
        if (inner == "src/main.rs" || inner.starts_with("src/bin/")) && !allowed(path) {
            report.add(path, 1, "sake-cli の外の実行ファイル: 使う人へのコマンドは `sake` のサブコマンドにする (crates/sake-cli/src/main.rs が振り分ける)");
        }
    }
    for (path, text) in repo.under("crates/", "/Cargo.toml") {
        for (at, line) in text.lines().enumerate() {
            if line.trim() == "[[bin]]" && !allowed(path) {
                report.add(path, at.saturating_add(1), "sake-cli の外の [[bin]]: 使う人へのコマンドは `sake` のサブコマンドにする");
            }
        }
    }
}

/// 規則 one-cli と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "one-cli",
    kind: crate::Kind::Structure,
    about: "使う人へのコマンドは一つの実行ファイル `sake` (sake-cli) のサブコマンドで、他の crate は実行ファイルを持たない (開発の道具 sake-lint・sake-testkit を除く)",
    check: one_cli,
    breaks: &[
        |repo| repo.edit("crates/sake-prof/src/main.rs", |_| "fn main() {}\n".to_owned()),
        |repo| repo.edit("crates/sake-bench/src/bin/gate.rs", |_| "fn main() {}\n".to_owned()),
        |repo| repo.append("crates/sake-bench/Cargo.toml", "[[bin]]\nname = \"sake-bench\"\npath = \"src/command.rs\""),
    ],
};
