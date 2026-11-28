//! 作品ごとの互換設定の約束 (docs/plan.md の D3): 回避策は compat/ の設定 (crates/sake/src/compat.rs
//! が読む) だけが持ち、製品のコードは作品で分岐しない。
//!
//! - 製品のコードの文字列に、実行ファイルの名前 (`.exe`) を書かない。
//! - compat/ の設定の作品の名前と対象の SHA-256 を、製品のコードに書かない。
//! - 実行ファイルの SHA-256 を計るのは、互換設定の照合 (compat.rs) と記録 (trace/) だけ。
//! - compat/ の設定はどれも対象 (title・sha256) を持ち、回避策はどれも設定・値・理由・条件・検証結果を持つ。

use crate::{Repo, Report};

/// 製品のコード (互換層・カーネルとの接続・実行器・ホスト)。
const PRODUCT: [(&str, &str); 7] = [
    ("crates/sake/src/", ".rs"),
    ("crates/sake-cpu/src/", ".rs"),
    ("crates/sake-wasm/src/", ".rs"),
    ("crates/sake-ssa/src/", ".rs"),
    ("crates/sake-wasmi/src/", ".rs"),
    ("crates/sake-node/src/", ".rs"),
    ("node/", ".mjs"),
];
/// 互換設定を読む所。
pub(crate) const COMPAT_RS: &str = "crates/sake/src/compat.rs";
/// 互換設定の置き場。
pub(crate) const COMPAT_DIR: &str = "compat/";
/// 実行ファイルの SHA-256 を計ってよい所。
const HASHING: [&str; 2] = [COMPAT_RS, "crates/sake/src/trace/"];

/// コメントでない行の、`"..."` の中身。
fn literals(line: &str) -> Vec<&str> {
    let code = line.trim_start();
    if code.starts_with("//") || code.starts_with('*') {
        return Vec::new();
    }
    code.split('"').skip(1).step_by(2).collect()
}

/// `キー = "値"` の値。
fn value<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let rest = line.trim().strip_prefix(key)?.trim_start().strip_prefix('=')?.trim();
    rest.strip_prefix('"')?.strip_suffix('"')
}

/// 互換設定の対象と回避策の欄を確かめ、作品の名前と SHA-256 を返す。
fn profile(path: &str, text: &str, report: &mut Report) -> Vec<String> {
    let mut names = Vec::new();
    let mut blocks: Vec<(usize, Vec<&str>)> = Vec::new();
    for (at, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed == "[target]" || trimmed == "[[workaround]]" {
            blocks.push((at.saturating_add(1), Vec::new()));
        } else if let Some((_, keys)) = blocks.last_mut()
            && let Some((key, _)) = trimmed.split_once('=')
        {
            keys.push(key.trim());
        }
        for key in ["title", "sha256"] {
            if let Some(found) = value(line, key) {
                names.push(found.to_owned());
            }
        }
    }
    let target = ["title", "sha256"];
    let workaround = ["setting", "value", "reason", "condition", "verified"];
    if blocks.is_empty() {
        report.add(path, 1, "[target] が無い");
    }
    for (index, (line, keys)) in blocks.iter().enumerate() {
        let required: &[&str] = if index == 0 { &target } else { &workaround };
        for key in required.iter().filter(|key| !keys.contains(key)) {
            report.add(path, *line, format!("{key} が無い"));
        }
    }
    names
}

/// 製品のコードは作品で分岐しない。回避策は compat/ の設定だけが持つ。
pub(crate) fn compat_titles(repo: &Repo, report: &mut Report) {
    let mut forbidden = Vec::new();
    for (path, text) in repo.under(COMPAT_DIR, ".toml") {
        forbidden.extend(profile(path, text, report));
    }
    if !repo.text(COMPAT_RS).contains("pub fn apply(") {
        report.add(COMPAT_RS, 1, "互換設定を当てる所 (Profile::apply) が無い");
    }
    for (prefix, suffix) in PRODUCT {
        for (path, text) in repo.under(prefix, suffix) {
            for (at, line) in text.lines().enumerate() {
                let line_no = at.saturating_add(1);
                for literal in literals(line) {
                    if literal.to_ascii_lowercase().contains(".exe") {
                        report.add(path, line_no, format!("実行ファイルの名前「{literal}」で分岐している (回避策は compat/ の設定に書く)"));
                    }
                }
                for name in forbidden.iter().filter(|name| line.contains(name.as_str())) {
                    report.add(path, line_no, format!("互換設定の作品「{name}」を製品のコードに書いている"));
                }
                if line.contains("Sha256") && !HASHING.iter().any(|allowed| path.starts_with(allowed)) {
                    report.add(path, line_no, "実行ファイルの SHA-256 は互換設定の照合と記録だけが計る");
                }
            }
        }
    }
}
