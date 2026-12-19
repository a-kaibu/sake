//! `VirtualQuery` は先頭のページと状態・権限が違うページに着いたら止まる (`same_run`)。確保の終わり
//! までの並びを全て集める `runs` (確定と確定の取り消しの戻しに使う) を使うと、大きな予約の中の
//! 一ページを問うたびに確保の全てのマッピングを読んで集める (こたのレビュー ada52fb7 §3)。
//!
//! crates/sake/src/win/kernel32/vm.rs の `fn virtual_query` の本体で `.runs(` を使わない。結果は同じで
//! 手間だけが増えるので試験の答えでは見分けられず、関数の中で使ってはいけない呼び出しとして構造の規則にする。

use crate::{Repo, Report, Rule};

/// 問い合わせの実装。
const FILE: &str = "crates/sake/src/win/kernel32/vm.rs";

/// 問い合わせの関数の始まり。
const START: &str = "pub fn virtual_query(";

/// `VirtualQuery` が並びを全て集めない。
pub fn query_scan(repo: &Repo, report: &mut Report) {
    let text = repo.text(FILE);
    let Some(start) = text.lines().position(|line| line.contains(START)) else {
        report.add(FILE, 1, "virtual_query が無い");
        return;
    };
    for (at, line) in text.lines().enumerate().skip(start.saturating_add(1)) {
        if line.starts_with("    }") {
            break;
        }
        if line.contains(".runs(") {
            report.add(FILE, at.saturating_add(1), "VirtualQuery で確保の終わりまでの並びを集めない。状態か権限が変わる所で止まる same_run を使う");
        }
    }
}

/// 自己試験: 問い合わせの中で並びを全て集める。
fn collect_all(repo: &mut Repo) {
    repo.edit(FILE, |text| text.replacen("        let page = align_down(addr, PAGE);\n", &format!("        let page = align_down(addr, PAGE);\n        let _all = self{}env, Pages {{ first: page, end: page }})?;\n", ".runs("), 1));
}

/// 自己試験の壊し方。
pub(crate) const BREAKS: [fn(&mut Repo); 1] = [collect_all];

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "query-scan",
    kind: crate::Kind::Structure,
    about: "VirtualQuery は状態か権限が変わる所で止まり、確保の終わりまでの並びを集める runs を使わない",
    check: query_scan,
    breaks: &BREAKS,
};
