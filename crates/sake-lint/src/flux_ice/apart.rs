//! 組の別々の所を分ける型紙を `|` でまとめ、条件を付けた腕 (`(Way::Whole, _) | (_, None) if spare => ..`): Flux の type_env.rs が
//! 「unexpected types」で止まった (画像の並びの描き方、comctl32/imagelist/drawing.rs。PR #379 の flux の失敗)。条件が無いか、同じ所だけを
//! 分けるなら止まらない。

use syn::visit::Visit;
use syn::{Arm, ExprMatch, Pat};

use crate::Report;

const WHY: &str = "組の別々の所を分ける型紙を `|` でまとめた腕 (`(A::B, _) | (_, None) if ..`) に条件を付けると Flux が合流で止まる (type_env.rs の unexpected types。一つの列挙にまとめて分け、腕の中で if を使う)";

pub(super) fn check(path: &str, text: &str, report: &mut Report) {
    // 条件付きの腕が組の型紙を並べる書き方の無い、大半のファイルでは構文木をたどらない。
    if !text.contains(") | (") && !text.lines().any(|line| line.trim_start().starts_with("| (")) {
        return;
    }
    if let Ok(file) = report.parsed(text) {
        Apart { path, report }.visit_file(&file);
    }
}

struct Apart<'a> {
    path: &'a str,
    report: &'a mut Report,
}

impl<'ast> Visit<'ast> for Apart<'_> {
    fn visit_expr_match(&mut self, node: &'ast ExprMatch) {
        if node.arms.iter().any(apart) {
            self.report.add(self.path, node.match_token.span.start().line, WHY);
        }
        syn::visit::visit_expr_match(self, node);
    }
}

/// 条件付きで、`|` で並べた組の型紙が別々の所を分ける腕か。
fn apart(arm: &Arm) -> bool {
    let Pat::Or(cases) = &arm.pat else { return false };
    let mut parted = cases.cases.iter().map(places);
    let first = parted.next().flatten();
    arm.guard.is_some() && first.is_some() && parted.any(|other| other.is_some() && other != first)
}

/// 組の型紙の、値を分ける所 (`_` と名前だけの所は分けない)。
fn places(pat: &Pat) -> Option<Vec<bool>> {
    let Pat::Tuple(tuple) = pat else { return None };
    Some(tuple.elems.iter().map(|elem| !matches!(elem, Pat::Wild(_)) && !matches!(elem, Pat::Ident(name) if name.subpat.is_none() && name.ident.to_string().starts_with(|first: char| first.is_ascii_lowercase()))).collect())
}

const APART: &str = "
fn broken_apart(way: Way, mask: Option<u32>, spare: bool) -> u32 {
    match (way, mask) {
        (Way::Whole, _) | (_, None) if spare => 1,
        (Way::Whole, _) | (_, None) => 2,
        (Way::Copy, Some(mask)) => mask,
    }
}
";

/// 自己試験: 画像の描き方とマスクの有無を、条件付きの一つの腕にまとめる。
pub(super) fn broken(repo: &mut crate::Repo) {
    repo.append("crates/sake/src/win/comctl32/imagelist/drawing.rs", APART);
}

#[cfg(test)]
mod tests {
    use super::{APART, check};
    use crate::Report;

    /// 止まるのは、別々の所を分ける組を並べた腕に条件があるときだけ (Flux で一つずつ確かめた形)。
    #[test]
    fn only_a_guarded_arm_over_different_places_is_found() {
        let count = |text: &str| {
            let mut report = Report::new("flux-ice");
            check("sample.rs", text, &mut report);
            report.findings.len()
        };
        assert_eq!(count(APART), 1);
        assert_eq!(count(&APART.replace(" if spare => 1", " => 1")), 0);
        assert_eq!(count(&APART.replace("(Way::Whole, _) | (_, None) if spare", "(Way::Whole, _) if spare")), 0);
        assert_eq!(count(&APART.replace("(Way::Whole, _) | (_, None) if spare", "(Way::Whole, _) | (Way::Copy, _) if spare")), 0);
    }
}
