//! 関数の名前を引数 `api` で受け取る共通の手続き (`LoadLibraryA` と `LoadLibraryExA` の `load` など) が、
//! 中で `const API` を宣言すると、引数を無視して別の関数の名前で `Unsupported` を報告する
//! (`LoadLibraryExA` の止まりが `LoadLibraryA` と出た)。
//!
//! crates/sake/src の、引数に `api: &'static str` を持つ関数の本体で `const API` を宣言しない。

use crate::{Repo, Report, Rule};

/// 調べる所。
const ROOT: &str = "crates/sake/src/";

/// 関数の名前を受け取る引数。
const PARAM: &str = "api: &'static str";

/// 引数を覆い隠す宣言。
const SHADOW: &str = "const API";

/// 関数の名前を受け取る手続きが、別の名前を宣言して使わない。
pub fn api_shadow(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under(ROOT, ".rs") {
        let mut inside: Option<String> = None;
        for (at, line) in text.lines().enumerate() {
            let trimmed = line.trim_start();
            let indent = line.len().saturating_sub(trimmed.len());
            if let Some(end) = &inside {
                if line.starts_with(end.as_str()) {
                    inside = None;
                } else if trimmed.starts_with(SHADOW) {
                    report.add(path, at.saturating_add(1), "関数の名前を引数 api で受け取る手続きの中で const API を宣言しない。引数の api を使う");
                }
                continue;
            }
            if line.contains("fn ") && line.contains(PARAM) && line.ends_with('{') {
                inside = Some(format!("{}}}", " ".repeat(indent)));
            }
        }
    }
}

/// 自己試験: `LoadLibraryA` と共通の手続きが自分の名前を宣言する。
fn shadow_in_load(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/kernel32/dynamic.rs", |text| text.replacen("-> Result<Reply, End> {\n    if name == 0 {", &format!("-> Result<Reply, End> {{\n    {SHADOW}: &str = \"LoadLibraryA\";\n    let _ = API;\n    if name == 0 {{"), 1));
}

/// 自己試験の壊し方。
pub(crate) const BREAKS: [fn(&mut Repo); 1] = [shadow_in_load];

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "api-shadow",
    kind: crate::Kind::Structure,
    about: "関数の名前を引数 api で受け取る手続きは const API を宣言せず、引数の名前で報告する",
    check: api_shadow,
    breaks: &BREAKS,
};
