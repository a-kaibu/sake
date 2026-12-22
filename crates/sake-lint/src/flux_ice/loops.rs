//! Flux が「impossible case reached」で止まった、繰り返しの書き方 (D3D11 の Flux の検査で見つけたもの)。
//!
//! - `let 名前 = 表.iter();` で束ねた繰り返しに、組の形の閉包の filter と map を続ける: projections.rs が止まった
//!   (外した所を集める、d3d11/bind.rs)。for 文で集める。
//! - `?` で抜ける式を範囲の端に書いた for 文 (`for at in 0..place(bytes, 28)? {`) の中で、外の `Option` を入れ直す
//!   (`last = Some(found);`): infer.rs が止まった (シェーダの区画を探す、d3d11/dxbc.rs)。端を先に変数へ束ねれば止まらない。

use crate::{Repo, Report};

/// `at` 行が、前の行で `let 名前 = ...iter();` と束ねた繰り返しに、組の形の閉包の filter と map を続けるか。
///
/// # 契約
/// - 後: `名前.filter(|(` と `.map(|(` が同じ行にあり、近い前の行がその名前を `.iter()` で束ねれば真
fn bound_iter_filter_map(lines: &[&str], at: usize) -> bool {
    let Some((before, after)) = lines.get(at).and_then(|line| line.split_once(".filter(|(")) else { return false };
    if !after.contains(".map(|(") {
        return false;
    }
    let name = before.rsplit(|c: char| !c.is_ascii_alphanumeric() && c != '_').next().unwrap_or_default();
    let head = format!("let {name} = ");
    !name.is_empty() && lines.iter().take(at).rev().take(8).any(|line| line.trim_start().starts_with(&head) && line.trim_end().ends_with(".iter();"))
}

/// `?` を範囲の端に含む for 文の中で、外の変数へ `Some(..)` を入れ直す行の番号。
///
/// # 契約
/// - 後: 「for 名前 in ..」の範囲の端に `?` があり、その for 文の中 (字下げの深い所) で「名前 = Some(」を書く行の番号 (0 始まり)
fn refilled_in_fallible_range(lines: &[&str]) -> Vec<usize> {
    let mut found = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let body = line.trim_start();
        let Some((_, range)) = body.strip_prefix("for ").and_then(|rest| rest.split_once(" in ")) else { continue };
        if !(range.contains("..") && range.contains('?') && range.ends_with('{')) {
            continue;
        }
        let depth = line.len().saturating_sub(body.len());
        let inside = lines.iter().enumerate().skip(at.saturating_add(1)).take_while(|(_, next)| next.trim().is_empty() || next.len().saturating_sub(next.trim_start().len()) > depth);
        found.extend(inside.filter(|(_, next)| refills(next)).map(|(index, _)| index));
    }
    found
}

/// 行が、束ね直しでなく変数へ `Some(..)` を入れるか。
///
/// # 契約
/// - 後: 行の頭か match の腕の `=> ` の後が「小文字の名前 = Some(」なら真
fn refills(line: &str) -> bool {
    let statement = line.rsplit_once("=> ").map_or(line, |(_, rest)| rest).trim_start();
    statement.split_once(" = Some(").is_some_and(|(name, _)| !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_'))
}

/// `lines` に、この部品の扱う止まる形が無い。
///
/// # 契約
/// - 後: 止まる形の行ごとに一つの違反を足す
/// - 変える: report
pub(super) fn check(path: &str, lines: &[&str], report: &mut Report) {
    for at in 0..lines.len() {
        if bound_iter_filter_map(lines, at) {
            report.add(path, at.saturating_add(1), "`let 名前 = ...iter();` で束ねた繰り返しに、組の形の閉包の filter と map を続けると Flux が ICE で止まる (impossible case reached。for 文で集める)");
        }
    }
    for at in refilled_in_fallible_range(lines) {
        report.add(path, at.saturating_add(1), "`?` を範囲の端に書いた for 文の中で外の Option を入れ直すと Flux が ICE で止まる (impossible case reached。端を先に変数へ束ねる)");
    }
}

/// 自己試験: 束ねた表の繰り返しを、組の形の閉包の filter と map で集める (crates/sake/src/win/d3d11/bind.rs の `unbind` で止まった形)。
pub(super) fn bound_filter_then_map(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/user32/desktop.rs", |text| {
        format!("{text}\nfn broken(bound: &std::collections::BTreeMap<u32, u32>) -> Vec<u32> {{\n    let bound = bound.iter();\n    bound{}_, id)| **id != 0){}slot, _)| *slot).collect()\n}}\n", ".filter(|(", ".map(|(")
    });
}

/// 自己試験: 範囲の端の `?` と、外の `Option` の入れ直しを一つの for 文に書く。
pub(super) fn fallible_range(repo: &mut Repo) {
    repo.append("crates/sake/src/win/d3d11/dxbc.rs", "\nfn broken(bytes: &[u8]) -> Option<u32> {\n    let mut last = None;\n    for at in 0..place(bytes, 28)? {\n        let found = word(bytes, at)?;\n        if found == 3 {\n            last = Some(found);\n        }\n    }\n    last\n}\n");
}

#[cfg(test)]
mod tests {
    use super::refilled_in_fallible_range;

    #[test]
    fn only_a_refill_inside_a_fallible_range_is_found() {
        assert_eq!(refilled_in_fallible_range(&["for at in 0..many()? {", "    match at {", "        1 => last = Some(at),", "    }", "}"]), [2]);
        assert_eq!(refilled_in_fallible_range(&["for at in 0..many {", "    last = Some(at);", "}"]), [0usize; 0]);
        assert_eq!(refilled_in_fallible_range(&["for at in 0..many()? {", "    let last = Some(at);", "}", "last = Some(1);"]), [0usize; 0]);
    }
}
