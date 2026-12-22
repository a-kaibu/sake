//! 作品ごとの互換設定の約束 (docs/plan.md の D3): 回避策は compat/ の設定 (crates/sake/src/compat.rs
//! が読む) だけが持ち、製品のコードは作品で分岐しない。
//!
//! - 製品のコードの文字列に、実行ファイルの名前 (`.exe`) を書かない。
//! - compat/ の設定の作品の名前と対象の SHA-256 を、製品のコードに書かない。
//! - 実行ファイルの SHA-256 を計るのは、互換設定の照合 (compat.rs) と記録 (trace/) だけ。
//! - compat/ の設定はどれも対象 (title・sha256) を持ち、回避策はどれも設定・値・理由・条件・検証結果を持つ。

use serde::Deserialize;

use crate::doc;
use crate::{Repo, Report};

/// 製品のコード (互換層・カーネルとの接続・実行器・ホスト)。
const PRODUCT: [(&str, &str); 16] = [
    ("crates/sake/src/", ".rs"),
    ("crates/sake-cli/src/", ".rs"),
    ("crates/sake-host-fake/src/", ".rs"),
    ("crates/sake-host-native/src/", ".rs"),
    ("crates/sake-cpu/src/", ".rs"),
    ("crates/sake-guestmem/src/", ".rs"),
    ("crates/sake-image/src/", ".rs"),
    ("crates/sake-macho/src/", ".rs"),
    ("crates/sake-mpeg1/src/", ".rs"),
    ("crates/sake-jit/src/", ".rs"),
    ("crates/sake-wasm/src/", ".rs"),
    ("crates/sake-ssa/src/", ".rs"),
    ("crates/sake-wasmi/src/", ".rs"),
    ("crates/sake-node/src/", ".rs"),
    ("crates/sake-win16/src/", ".rs"),
    ("node/", ".mjs"),
];
/// 互換設定を読む所。
pub(crate) const COMPAT_RS: &str = "crates/sake/src/compat.rs";
/// 互換設定の置き場。
pub(crate) const COMPAT_DIR: &str = "compat/";
/// 実行ファイルの SHA-256 を計ってよい所。
const HASHING: [&str; 2] = [COMPAT_RS, "crates/sake/src/trace/"];

/// コメントでない行の、`"..."` の中身。
/// 文字列が実行ファイルの名前 (`.exe` の前に名前の文字のあるもの) を含むか。拡張子だけ (`.exe`、CreateProcessA が足す
/// 既定の拡張子) は名前でない。
fn names_executable(literal: &str) -> bool {
    let lower = literal.to_ascii_lowercase();
    lower.match_indices(".exe").any(|(at, _)| lower[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '$')))
}

fn literals(line: &str) -> Vec<&str> {
    let code = line.trim_start();
    if code.starts_with("//") || code.starts_with('*') {
        return Vec::new();
    }
    code.split('"').skip(1).step_by(2).collect()
}

/// 互換設定の対象。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Target {
    title: String,
    sha256: String,
}

/// 一つの回避策。欄は全て要る (lint は値を照合しない。値を解釈するのは compat.rs)。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Workaround {
    #[serde(rename = "setting")]
    _setting: String,
    #[serde(rename = "value")]
    _value: String,
    #[serde(rename = "reason")]
    _reason: String,
    #[serde(rename = "condition")]
    _condition: String,
    #[serde(rename = "verified")]
    _verified: String,
}

/// 一つの互換設定。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    target: Target,
    #[serde(rename = "workaround", default)]
    _workaround: Vec<Workaround>,
}

/// 製品のコードは作品で分岐しない。回避策は compat/ の設定だけが持つ。
pub(crate) fn compat_titles(repo: &Repo, report: &mut Report) {
    let mut forbidden = Vec::new();
    for (_, profile) in doc::load_under::<Profile>(repo, COMPAT_DIR, report) {
        forbidden.push(profile.value.target.title);
        forbidden.push(profile.value.target.sha256);
    }
    if !repo.text(COMPAT_RS).contains("pub fn apply(") {
        report.add(COMPAT_RS, 1, "互換設定を当てる所 (Profile::apply) が無い");
    }
    for (prefix, suffix) in PRODUCT {
        for (path, text) in repo.under(prefix, suffix) {
            for (at, line) in text.lines().enumerate() {
                let line_no = at.saturating_add(1);
                for literal in literals(line) {
                    if names_executable(literal) {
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

#[cfg(test)]
mod tests {
    use super::names_executable;

    /// 名前のある実行ファイルは見つけ、拡張子だけは見逃す。
    #[test]
    fn only_named_executables_are_flagged() {
        assert!(names_executable("Game.EXE"));
        assert!(names_executable("C:\\setup.exe"));
        assert!(names_executable("is-$1.exe"));
        assert!(!names_executable(".exe"));
        assert!(!names_executable("\\.exe"));
        assert!(!names_executable("no extension"));
    }
}
