//! 作品ごとの互換設定の約束 (docs/plan.md の D3): 回避策は compat/ の設定 (crates/sake/src/compat.rs
//! が読む) だけが持ち、製品のコードは作品で分岐しない。
//!
//! - 製品のコードの文字列に、実行ファイルの名前 (`.exe`) を書かない。
//! - compat/ の設定の作品の名前と対象の SHA-256 を、製品のコードに書かない。
//! - 実行ファイルの SHA-256 を計るのは、互換設定の照合 (compat.rs) と記録 (trace/) だけ。
//! - compat/ の設定はどれも対象 (title・sha256) を持ち、回避策はどれも設定・値・理由・条件・検証結果を持つ。

use serde::Deserialize;

use crate::doc;
use crate::{Repo, Report, Rule};

/// 互換設定を読む所。
pub(crate) const COMPAT_RS: &str = "crates/sake/src/compat.rs";
/// 互換設定の置き場。
pub(crate) const COMPAT_DIR: &str = "compat/";
/// 実行ファイルの SHA-256 を計ってよい所。
const HASHING: [&str; 2] = [COMPAT_RS, "crates/sake/src/trace/"];

/// 規則 compat-titles。
pub(crate) const RULE: Rule = Rule {
    id: "compat-titles", kind: crate::Kind::Structure,
    about: "製品のコードは作品で分岐しない (実行ファイルの名前・互換設定の作品の名前と SHA-256 を書かず、実行ファイルを計るのは照合と記録だけ)。互換設定は対象と、回避策ごとに設定・値・理由・条件・検証結果を持つ",
    check: compat_titles,
    breaks: &[
        |repo| repo.append("crates/sake/src/win/user32/api.rs", "fn quirk(name: &str) -> bool { name == \"Game.EXE\" }"),
        |repo| {
            repo.append("compat/sample.toml", "[target]\ntitle = \"見本の作品\"\nsha256 = \"00\"\n");
            repo.append("crates/sake/src/run.rs", "const TITLE: &str = \"見本の作品\";");
        },
        |repo| repo.append("crates/sake/src/win/api.rs", "fn id(image: &[u8]) -> [u8; 32] { sha2::Sha256::digest(image).into() }"),
        |repo| repo.append("compat/sample.toml", "[target]\ntitle = \"t\"\nsha256 = \"00\"\n\n[[workaround]]\nsetting = \"speakers\"\nvalue = \"none\"\ncondition = \"c\"\nverified = \"v\"\n"),
        |repo| repo.edit(COMPAT_RS, |text| text.replace("pub fn apply(", "pub fn use_on(")),
    ],
};

/// 文字列が実行ファイルの名前 (`.exe` の前に名前の文字のあるもの) を含むか。拡張子だけ (`.exe`、CreateProcessA が足す
/// 既定の拡張子) は名前でない。
fn names_executable(literal: &str) -> bool {
    let lower = literal.to_ascii_lowercase();
    lower.match_indices(".exe").any(|(at, _)| lower[..at].chars().next_back().is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '$')))
}

/// コメントでない行の、`"..."` の中身。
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
fn compat_titles(repo: &Repo, report: &mut Report) {
    let mut forbidden = Vec::new();
    for (_, profile) in doc::load_under::<Profile>(repo, COMPAT_DIR, report) {
        forbidden.push(profile.value.target.title);
        forbidden.push(profile.value.target.sha256);
    }
    if !repo.text(COMPAT_RS).contains("pub fn apply(") {
        report.add(COMPAT_RS, 1, "互換設定を当てる所 (Profile::apply) が無い");
    }
    // 製品の crate (契約の範囲と同じ一覧) と Node のホスト。
    for (prefix, suffix) in crate::contract::SCOPE.iter().map(|prefix| (*prefix, ".rs")).chain([("node/", ".mjs")]) {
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
