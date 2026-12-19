//! 黙った代用の台帳: 整数の変換に失敗したら別の値で続ける書き方 (`try_from(..).unwrap_or(..)`) は増やさない。
//!
//! 変換の失敗を 0 や最大値に読み替えると、ゲストへ書く値や表の添字が黙って変わる。型で失敗しない形
//! (`guest::host_len` のように幅をコンパイル時に確かめる、範囲の決まった値を列挙型で持つ、`checked_*` と `?`
//! で拒む) へ直していく (こた 2026-12-19「守ってるところ以外も積極的に」)。残りはファイルごとの数を
//! docs/silent-fallbacks.tsv に載せ、増えたら落ち、減ったら台帳を同じ数へ減らさせる (減らす一方)。

use crate::{Repo, Report, Rule};

/// 台帳。
const FALLBACKS_TSV: &str = "docs/silent-fallbacks.tsv";

/// 行の中の、変換の失敗を別の値で読み替える所 (`try_from(` の閉じ括弧の直後が `.unwrap_or(`) の数。
///
/// # 契約
/// - 後: 註釈の前の部分で、`try_from(` に対応する `)` の直後が `.unwrap_or(` か `.unwrap_or_else(` か
///   `.unwrap_or_default()` である数
fn fallbacks(line: &str) -> usize {
    let code = line.split("//").next().unwrap_or("");
    let mut count = 0usize;
    let mut rest = code;
    while let Some(at) = rest.find("try_from(") {
        let after = rest.get(at.saturating_add("try_from(".len())..).unwrap_or("");
        let mut depth = 1usize;
        let mut end = None;
        for (index, byte) in after.bytes().enumerate() {
            match byte {
                b'(' => depth = depth.saturating_add(1),
                b')' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        end = Some(index);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(end) = end else { break };
        let tail = after.get(end.saturating_add(1)..).unwrap_or("");
        if [".unwrap_or(", ".unwrap_or_else(", ".unwrap_or_default()"].iter().any(|fallback| tail.starts_with(fallback)) {
            count = count.saturating_add(1);
        }
        rest = after;
    }
    count
}

/// 製品のコード (crates/*/src、sake-lint を除く) のファイルごとの数。0 のファイルは載せない。
///
/// # 契約
/// - 後: 道筋の順の、数が 1 以上のファイルと数
pub fn counted(repo: &Repo) -> Vec<(String, usize)> {
    let mut rows = Vec::new();
    for (path, text) in repo.under("crates/", ".rs") {
        if !path.contains("/src/") || path.starts_with("crates/sake-lint/") {
            continue;
        }
        let count = text.lines().map(fallbacks).sum::<usize>();
        if count > 0 {
            rows.push((path.to_owned(), count));
        }
    }
    rows.sort();
    rows
}

/// 台帳と数が同じか。
pub fn silent_fallbacks(repo: &Repo, report: &mut Report) {
    let mut listed: Vec<(String, usize, usize)> = Vec::new();
    for (at, line) in repo.text(FALLBACKS_TSV).lines().enumerate() {
        let row = at.saturating_add(1);
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let Some((path, count)) = line.split_once('\t') else {
            report.add(FALLBACKS_TSV, row, "`道筋<TAB>数` の形でない");
            continue;
        };
        let Ok(count) = count.parse::<usize>() else {
            report.add(FALLBACKS_TSV, row, format!("数 `{count}` が読めない"));
            continue;
        };
        listed.push((path.to_owned(), count, row));
    }
    let counted = counted(repo);
    for (path, count) in &counted {
        match listed.iter().find(|(listed_path, _, _)| listed_path == path) {
            None => report.add(path, 1, format!("変換の失敗を別の値で読み替える所 (try_from(..).unwrap_or(..)) が {count} か所増えた。失敗しない型にするか、拒む")),
            Some((_, was, row)) if count > was => {
                report.add(path, 1, format!("変換の失敗を別の値で読み替える所 (try_from(..).unwrap_or(..)) が {was} から {count} に増えた。失敗しない型にするか、拒む (台帳 {FALLBACKS_TSV}:{row})"));
            }
            Some((_, was, row)) if count < was => report.add(FALLBACKS_TSV, *row, format!("{path} は {count} か所に減った。台帳を {count} にする")),
            Some(_) => {}
        }
    }
    for (path, _, row) in &listed {
        if !counted.iter().any(|(counted_path, _)| counted_path == path) {
            report.add(FALLBACKS_TSV, *row, format!("{path} にはもう無い。行を消す"));
        }
    }
}

/// 自己試験: 新しい読み替えを書く。
fn new_fallback(repo: &mut Repo) {
    repo.append("crates/sake/src/guest.rs", &["fn broken(value: u64) -> u32 {\n    u32::try_", "from(value).unwrap_or(0)\n}\n"].concat());
}

/// 自己試験: 台帳の最初の行の数を一つ多くしたまま (直した後に台帳を減らさない)。
fn stale_count(repo: &mut Repo) {
    repo.edit(FALLBACKS_TSV, |text| {
        let mut out = String::new();
        let mut changed = false;
        for line in text.lines() {
            match line.split_once('\t') {
                Some((path, count)) if !changed && !line.starts_with('#') => {
                    let more = count.parse::<usize>().map_or(1, |count| count.saturating_add(1));
                    out.push_str(&format!("{path}\t{more}\n"));
                    changed = true;
                }
                _ => {
                    out.push_str(line);
                    out.push('\n');
                }
            }
        }
        out
    });
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "silent-fallbacks",
    kind: crate::Kind::Ledger,
    about: "整数の変換に失敗したら別の値で続ける所 (try_from(..).unwrap_or(..)) は、docs/silent-fallbacks.tsv のファイルごとの数より増やさず、減ったら台帳も減らす",
    check: silent_fallbacks,
    breaks: &[new_fallback, stale_count],
};

#[cfg(test)]
mod tests {
    use super::fallbacks;

    #[test]
    fn fallbacks_are_counted_after_the_matching_parenthesis() {
        assert_eq!(fallbacks("let a = u32::try_from(x.len()).unwrap_or(0);"), 1);
        assert_eq!(fallbacks("let a = usize::try_from(f(g(1))).unwrap_or_else(|_| 0) + i32::try_from(y).unwrap_or(1);"), 2);
        assert_eq!(fallbacks("let a = u32::try_from(x).ok()?.unwrap_or(0);"), 0);
        assert_eq!(fallbacks("let a = u32::try_from(x).map_err(|_| e)?;"), 0);
        assert_eq!(fallbacks("// u32::try_from(x).unwrap_or(0)"), 0);
    }
}
