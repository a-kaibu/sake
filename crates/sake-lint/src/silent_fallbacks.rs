//! 黙った代用 (`X::try_from(v).unwrap_or(..)`) の数の台帳。
//!
//! 変換に失敗したとき 0 や MAX を黙って入れる形を増やさない。数は構文木で数えるので、コメントや
//! 文字列の中の見た目だけの並びは数えず、行をまたぐ呼び出しも数える。

use std::collections::BTreeMap;

use crate::lints::rust_files;
use crate::{Repo, Report};

/// 数の台帳。
pub(crate) const SILENT_FALLBACKS: &str = "docs/silent-fallbacks.tsv";

/// 字句の列 `tokens` の中の黙った代用の行。グループの中も見るので、マクロの引数に書いたものも数える。
fn token_lines(tokens: &proc_macro2::TokenStream, out: &mut Vec<usize>) {
    use proc_macro2::TokenTree;
    let items: Vec<TokenTree> = tokens.clone().into_iter().collect();
    for (at, item) in items.iter().enumerate() {
        if let TokenTree::Group(group) = item {
            token_lines(&group.stream(), out);
        }
        let TokenTree::Ident(name) = item else { continue };
        if name != "try_from" {
            continue;
        }
        let after = items.get(at.saturating_add(1)..at.saturating_add(5)).unwrap_or(&[]);
        let fallback = matches!(after, [TokenTree::Group(input), TokenTree::Punct(dot), TokenTree::Ident(method), TokenTree::Group(_)]
            if input.delimiter() == proc_macro2::Delimiter::Parenthesis && dot.as_char() == '.' && matches!(method.to_string().as_str(), "unwrap_or" | "unwrap_or_else" | "unwrap_or_default"));
        if fallback {
            out.push(name.span().start().line);
        }
    }
}

/// 一つのファイルの、黙った代用の行。
fn lines(text: &str) -> Vec<usize> {
    use std::str::FromStr;
    let Ok(tokens) = proc_macro2::TokenStream::from_str(text) else { return Vec::new() };
    let mut out = Vec::new();
    token_lines(&tokens, &mut out);
    out
}

/// リポジトリの、ファイルごとの黙った代用の数 (0 のファイルは入れない)。
#[must_use]
pub fn counts(repo: &Repo) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    for (path, text) in rust_files(repo) {
        let count = lines(text).len();
        if count > 0 {
            out.insert(path.to_owned(), count);
        }
    }
    out
}

/// コマンド `silent-fallbacks` が書く台帳の本文。
#[must_use]
pub fn listing(repo: &Repo) -> String {
    let counts = counts(repo);
    let total: usize = counts.values().sum();
    let mut out = format!("# 黙った代用 (`X::try_from(v).unwrap_or(..)`) の数。sake-lint の silent-fallbacks が照合する。\n# 合計\t{total}\n");
    for (path, count) in counts {
        out.push_str(&format!("{path}\t{count}\n"));
    }
    out
}

/// 台帳の行 (`#` と空行を除く): (行番号、ファイル、数)。
fn ledger_rows(repo: &Repo, report: &mut Report) -> Vec<(usize, String, usize)> {
    let mut rows = Vec::new();
    for (at, line) in repo.text(SILENT_FALLBACKS).lines().enumerate() {
        let number = at.saturating_add(1);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((path, count)) = line.split_once('\t') else {
            report.add(SILENT_FALLBACKS, number, "行は `ファイル<TAB>数` で書く");
            continue;
        };
        let Ok(count) = count.parse::<usize>() else {
            report.add(SILENT_FALLBACKS, number, format!("`{count}` は数でない"));
            continue;
        };
        rows.push((number, path.to_owned(), count));
    }
    rows
}

/// 台帳の `# 合計` の行。
fn ledger_total(repo: &Repo, report: &mut Report) -> Option<usize> {
    let mut found = None;
    for (at, line) in repo.text(SILENT_FALLBACKS).lines().enumerate() {
        let number = at.saturating_add(1);
        let Some(total) = line.strip_prefix("# 合計	") else { continue };
        if found.is_some() {
            report.add(SILENT_FALLBACKS, number, "合計の行が二つある");
            continue;
        }
        match total.parse::<usize>() {
            Ok(total) => found = Some(total),
            Err(_) => report.add(SILENT_FALLBACKS, number, format!("合計 `{total}` は数でない")),
        }
    }
    if found.is_none() {
        report.add(SILENT_FALLBACKS, 1, "`# 合計<TAB>数` の行が無い");
    }
    found
}

/// 台帳が今の数とぴったり同じか。増えたときはもちろん、減ったときも台帳を写し直す。
/// 0 個の台帳にはファイルの行が無いので、空であること自体は違反でない。
pub(crate) fn silent_fallbacks(repo: &Repo, report: &mut Report) {
    if !repo.has(SILENT_FALLBACKS) {
        report.add(SILENT_FALLBACKS, 1, "台帳が無い。cargo run -q -p sake-lint -- silent-fallbacks の出力を写す");
        return;
    }
    let actual = counts(repo);
    let rows = ledger_rows(repo, report);
    let total = ledger_total(repo, report);
    let expected: BTreeMap<String, usize> = rows.iter().map(|(_, path, count)| (path.clone(), *count)).collect();
    if expected.len() != rows.len() {
        report.add(SILENT_FALLBACKS, 1, "同じファイルの行が二つある");
    }
    if let Some(total) = total {
        let sum: usize = rows.iter().map(|(_, _, count)| count).sum();
        if total != sum {
            report.add(SILENT_FALLBACKS, 1, format!("合計は {total}、ファイルの行の和は {sum}"));
        }
    }
    for (path, count) in &actual {
        match expected.get(path) {
            Some(ledger) if ledger == count => {}
            Some(ledger) => {
                let direction = if count > ledger { "増えている" } else { "減っている。台帳を写し直す" };
                report.add(SILENT_FALLBACKS, 1, format!("{path}: 台帳は {ledger}、今は {count} ({direction})"));
            }
            None => report.add(SILENT_FALLBACKS, 1, format!("{path}: 台帳に無いファイルに {count} 個ある")),
        }
    }
    for (line, path, _) in rows.iter().filter(|(_, path, _)| !actual.contains_key(path)) {
        report.add(SILENT_FALLBACKS, *line, format!("{path}: 台帳にあるが今は 0 個。行を消す"));
    }
}

/// 壊し方: 黙った代用を一つ足す。
pub(crate) fn added_fallback(repo: &mut Repo) {
    repo.append("crates/sake/src/mem.rs", "fn lint_added_fallback() { let _ = u32::try_from(0u64).unwrap_or(0); }");
}

/// 壊し方: 台帳の最初の数を一つ増やす。
pub(crate) fn wrong_count(repo: &mut Repo) {
    repo.edit(SILENT_FALLBACKS, |text| {
        let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
        if let Some(row) = lines.iter_mut().find(|line| !line.is_empty() && !line.starts_with('#')) {
            if let Some((path, count)) = row.split_once('\t')
                && let Ok(count) = count.parse::<usize>()
            {
                *row = format!("{path}\t{}", count.saturating_add(1));
            }
        } else if let Some(row) = lines.iter_mut().find(|line| line.starts_with("# 合計\t"))
            && let Some(total) = row.strip_prefix("# 合計\t").and_then(|total| total.parse::<usize>().ok())
        {
            *row = format!("# 合計\t{}", total.saturating_add(1));
        }
        lines.join("\n")
    });
}

/// 壊し方: 台帳に余分な行を足す。
pub(crate) fn extra_row(repo: &mut Repo) {
    repo.append(SILENT_FALLBACKS, "crates/sake/src/not-there.rs\t1");
}
