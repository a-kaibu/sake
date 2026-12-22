//! 複雑さの指標: ファイルと関数の大きさ。
//!
//! 行数を減らすこと自体は目的にしない。境界を越えたら、責務で分けるか、網羅的な match や
//! 命令の表のように分けると読みにくくなるものを docs/exceptions.toml に理由つきで載せる。

use crate::{Repo, Report, arch, exceptions};

/// ファイルのコードの行 (空行とコメントだけの行を除く) の上限。
pub const FILE_LINES: usize = 500;
/// 関数の行の上限 (宣言から閉じ括弧まで)。
pub const FUNCTION_LINES: usize = 120;

fn rust_files(repo: &Repo) -> impl Iterator<Item = (&str, &str)> {
    repo.under("", ".rs").filter(|(path, _)| path.starts_with("crates/") || path.starts_with("checks/"))
}

/// コードの行の数。
pub fn code_lines(text: &str) -> usize {
    arch::code_lines(text).filter(|(_, code)| !code.trim().is_empty()).count()
}

/// 関数と、その行の数と始まりの行。
pub fn functions(text: &str) -> Vec<(String, usize, usize)> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(line) = lines.get(at) {
        let indent = line.len().saturating_sub(line.trim_start().len());
        let trimmed = line.trim_start();
        let declaration = ["pub(super) fn ", "pub(crate) fn ", "pub const fn ", "pub fn ", "const fn ", "fn "]
            .iter()
            .find_map(|prefix| trimmed.strip_prefix(prefix));
        if let Some(rest) = declaration
            && !trimmed.trim_end().ends_with(';')
        {
            let name: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
            // 本体が同じ行で閉じる関数 (`fn f() {}`) は一行。次の同じ字下げの `}` まで数えると、後ろの
            // 関数まで一つに数えてしまう。
            if trimmed.trim_end().ends_with("{}") {
                out.push((name, 1, at.saturating_add(1)));
                at = at.saturating_add(1);
                continue;
            }
            let close = format!("{}}}", " ".repeat(indent));
            let end = lines.iter().enumerate().skip(at.saturating_add(1)).find(|(_, l)| l.starts_with(&close) && l.trim() == "}").map(|(i, _)| i);
            if let Some(end) = end {
                out.push((name, end.saturating_sub(at).saturating_add(1), at.saturating_add(1)));
                at = end;
            }
        }
        at = at.saturating_add(1);
    }
    out
}

/// ファイルのコードが FILE_LINES 行を超えない (台帳の例外を除く)。
pub fn file_size(repo: &Repo, report: &mut Report) {
    let ledger = exceptions::exceptions(repo, report);
    for (path, text) in rust_files(repo) {
        let count = code_lines(text);
        let excepted = exceptions::find(&ledger, "file-size", path).is_some();
        if count > FILE_LINES && !excepted {
            report.add(path, 1, format!("コードが {count} 行 (上限 {FILE_LINES})。責務で分けるか、docs/exceptions.toml に理由を書く"));
        }
        if count <= FILE_LINES && excepted {
            report.add(path, 1, format!("コードは {count} 行で上限に収まる。docs/exceptions.toml の例外を消す"));
        }
    }
}

/// 関数が FUNCTION_LINES 行を超えない (台帳の例外を除く)。
pub fn function_size(repo: &Repo, report: &mut Report) {
    let ledger = exceptions::exceptions(repo, report);
    for (path, text) in rust_files(repo) {
        for (name, count, line) in functions(text) {
            let location = format!("{path}#{name}");
            let excepted = exceptions::find(&ledger, "function-size", &location).is_some();
            if count > FUNCTION_LINES && !excepted {
                report.add(path, line, format!("fn {name} が {count} 行 (上限 {FUNCTION_LINES})。分けるか、docs/exceptions.toml に理由を書く"));
            }
            if count <= FUNCTION_LINES && excepted {
                report.add(path, line, format!("fn {name} は {count} 行で上限に収まる。docs/exceptions.toml の例外を消す"));
            }
        }
    }
}
