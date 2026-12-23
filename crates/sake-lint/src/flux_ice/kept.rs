//! 繰り返しの中で、まだ無いときだけ組か構造体を入れる (`if found.is_none() && tag == TAG { found = Some((base, size)); }`): infer.rs が
//! 「impossible case reached」で止まった (塊の初めの部分を選ぶ、d3d12/root/rts0.rs)。見つけたものを Vec に積み、後で初めのものを取る。
//!
//! 繰り返しの中で、まだ無いことと `?` で抜ける呼び出しを `&&` でつなぎ、続けて同じ変数へ入れる
//! (`if found.is_none() && surface(..)?.answers(asked) { found = Some(at); }`): flux-infer の infer.rs の 506 行が
//! 「impossible case reached」で止まった (付いた面を探す、ddraw/surface.rs)。探す関数に分け、見つけた所で返す。

use super::chains::variable;
use crate::{Repo, Report};

pub(super) fn check(path: &str, lines: &[&str], report: &mut Report) {
    for at in kept_first(lines) {
        report.add(path, at.saturating_add(1), "まだ無いときだけ組か構造体を同じ変数へ入れると Flux が ICE で止まる (impossible case reached。Vec に積み、後で初めのものを取る)");
    }
    for at in found_after_question(lines) {
        report.add(path, at.saturating_add(1), "まだ無いことと ? で抜ける呼び出しを && でつないで同じ変数へ入れると Flux が ICE で止まる (impossible case reached。探す関数に分け、見つけた所で返す)");
    }
}

/// まだ無いときだけ同じ変数へ組か構造体を入れる行の番号。
///
/// # 契約
/// - 後: 「if 名前.is_none()」の行のうち、次の行が「名前 = Some((」か「名前 = Some(大文字」で始まるものの番号 (0 始まり)
fn kept_first(lines: &[&str]) -> Vec<usize> {
    let mut found = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let Some((name, _)) = line.split_once("if ").and_then(|(_, rest)| rest.split_once(".is_none()")) else { continue };
        let next = lines.get(at.saturating_add(1)).map_or("", |next| next.trim_start());
        let first = next.strip_prefix(name).and_then(|rest| rest.strip_prefix(" = Some(")).and_then(|rest| rest.bytes().next());
        if variable(name) && first.is_some_and(|byte| byte == b'(' || byte.is_ascii_uppercase()) {
            found.push(at);
        }
    }
    found
}

/// 繰り返しの中の `if 名前.is_none() && ..?.. {` の次の行で `名前 = Some(` と入れる所の行の位置。
///
/// # 契約
/// - 後: 該当する行の位置 (0 から) の並び
fn found_after_question(lines: &[&str]) -> Vec<usize> {
    let mut found = Vec::new();
    for (at, (line, next)) in lines.iter().zip(lines.iter().skip(1)).enumerate() {
        let Some((name, rest)) = line.trim_start().strip_prefix("if ").and_then(|rest| rest.split_once(".is_none() && ")) else { continue };
        if rest.contains(")?") && next.trim_start().starts_with(&format!("{name} = Some(")) {
            found.push(at);
        }
    }
    found
}

const KEPT: &str = "
fn broken(rows: &[(u32, u32)], tag: u32) -> Option<(u32, u32)> {
    let mut found = None;
    for (name, size) in rows {
        if found.is_none() && *name == tag {
            found = Some((*name, *size));
        }
    }
    found
}
";

/// 自己試験: 初めの部分を、まだ無いときだけ覚える (PR #280 の flux の失敗)。
pub(super) fn broken(repo: &mut Repo) {
    repo.append("crates/sake/src/win/d3d12/root/rts0.rs", KEPT);
}

const SEARCHED: &str = "
fn broken(ddraw: &Ddraw, all: &[u32]) -> Result<Option<u32>, End> {
    let mut found = None;
    for at in all {
        if found.is_none() && surface(ddraw, API, *at)?.owns_backing {
            found = Some(*at);
        }
    }
    Ok(found)
}
";

/// 自己試験: 繰り返しの中で、まだ無いことと ? で抜ける呼び出しを && でつないで、同じ変数へ入れる (ddraw の付いた面を探す所の flux の失敗)。
pub(super) fn searched(repo: &mut Repo) {
    repo.append("crates/sake/src/win/ddraw/surface.rs", SEARCHED);
}

#[cfg(test)]
mod tests {
    use super::{KEPT, SEARCHED, check};
    use crate::Report;

    fn found(text: &str) -> usize {
        let mut report = Report::new("flux-ice");
        check("sample.rs", &text.lines().collect::<Vec<_>>(), &mut report);
        report.findings.len()
    }

    #[test]
    fn a_pair_kept_only_the_first_time_is_found() {
        assert_eq!(found(KEPT), 1);
        assert_eq!(found(&KEPT.replace("Some((*name, *size))", "Some(Part { name: *name })")), 1);
        // 無いときに整数を入れる形、いつも入れ直す形。
        assert_eq!(found(&KEPT.replace("Some((*name, *size))", "Some(*size)")), 0);
        assert_eq!(found(&KEPT.replace("found.is_none() && ", "")), 0);
    }
    #[test]
    fn a_fallible_search_kept_only_the_first_time_is_found() {
        assert_eq!(found(SEARCHED), 1);
        // `?` の無い条件、別の変数へ入れる形。
        assert_eq!(found(&SEARCHED.replace("surface(ddraw, API, *at)?.owns_backing", "*at > 3")), 0);
        assert_eq!(found(&SEARCHED.replace("found = Some", "other = Some")), 0);
    }
}
