//! 互換層の関数の台帳: 実装の表 (`api!`) と docs/apis.toml の関数・引数の数・扱わない使い方が一致する。

use std::collections::BTreeSet;

use crate::{Repo, Report};

/// 台帳。
pub(crate) const APIS_TOML: &str = "docs/apis.toml";
/// 関数の表のある所。
const WIN_DIR: &str = "crates/sake/src/win/";
/// 表が読めないときに指す所。
pub(crate) const API_RS: &str = "crates/sake/src/win/api.rs";

/// `"..."` の中身を順に返す。
fn literals(text: &str) -> Vec<&str> {
    text.split('"').skip(1).step_by(2).collect()
}

/// 互換層の関数の表と台帳 (docs/apis.toml) が一致し、扱わない使い方が両方にある。
pub(crate) fn api_ledger(repo: &Repo, report: &mut Report) {
    let mut table = BTreeSet::new();
    let sources: Vec<(&str, &str)> = repo.under(WIN_DIR, ".rs").collect();
    // 関数の表の行 (`api!(...)`) と、COM の仮想関数の表の実装した方法の行 (`Slot::Api(api!(...))`)。
    let rows = sources.iter().flat_map(|(_, text)| text.lines()).filter(|line| line.trim_start().trim_start_matches("Slot::Api(").starts_with("api!(\""));
    for line in rows {
        let quoted = literals(line);
        let inner = line.trim().trim_end_matches(',').trim_end_matches(')');
        let args = inner.rsplit(',').next().unwrap_or("").trim().to_owned();
        if let [module, name, ..] = quoted.as_slice() {
            table.insert(((*module).to_owned(), (*name).to_owned(), args));
        }
    }
    if table.is_empty() {
        report.add(API_RS, 1, "関数の表を読めない");
    }
    let ledger_text = repo.text(APIS_TOML);
    let mut ledger = BTreeSet::new();
    let mut current: (String, String, String) = Default::default();
    let field = |line: &str, key: &str| -> Option<String> {
        let rest = line.strip_prefix(key)?.trim_start().strip_prefix('=')?.trim();
        Some(rest.trim_matches('"').to_owned())
    };
    for line in ledger_text.lines().map(str::trim).chain(["[[api]]"]) {
        if line == "[[api]]" {
            if !current.1.is_empty() {
                ledger.insert(std::mem::take(&mut current));
            }
        } else if let Some(value) = field(line, "module") {
            current.0 = value;
        } else if let Some(value) = field(line, "name") {
            current.1 = value;
        } else if let Some(value) = field(line, "args") {
            current.2 = value;
        }
    }
    for missing in table.difference(&ledger) {
        report.add(APIS_TOML, 1, format!("{}!{} (引数 {}) が台帳に無い", missing.0, missing.1, missing.2));
    }
    for extra in ledger.difference(&table) {
        report.add(APIS_TOML, 1, format!("{}!{} (引数 {}) は実装の表に無い", extra.0, extra.1, extra.2));
    }
    // 扱わない使い方は、ゲストの誤りでも黙った近似でもなく、台帳に載せた範囲の外である。
    let mut cases = BTreeSet::new();
    for (path, text) in sources {
        for (at, line) in text.lines().enumerate() {
            let marked = line.contains("unsupported(") || line.contains("case: \"") || line.contains("Unsupported(\"");
            if !marked {
                continue;
            }
            for case in literals(line).into_iter().filter(|case| table.iter().all(|(_, name, _)| name != case)) {
                if !ledger_text.contains(&format!("\"{case}\"")) {
                    report.add(path, at.saturating_add(1), format!("扱わない使い方「{case}」が {APIS_TOML} に無い"));
                }
                cases.insert(case.to_owned());
            }
        }
    }
    // 台帳の扱わない使い方は、実装が実際に止める場合である (古い項目を残さない)。
    let mut listing = false;
    for (at, line) in ledger_text.lines().enumerate() {
        let line = line.trim();
        let listed = if line.starts_with("unsupported = [") {
            listing = !line.ends_with(']');
            true
        } else if listing {
            listing = line != "]";
            true
        } else {
            false
        };
        for case in literals(line).into_iter().filter(|case| listed && !cases.contains(*case)) {
            report.add(APIS_TOML, at.saturating_add(1), format!("台帳の扱わない使い方「{case}」を実装が止めない"));
        }
    }
}
