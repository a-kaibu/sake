//! 篩型の検査器 (Flux) が内部の誤り (ICE) で止まる書き方 (scripts/ci/flux.sh の CI で見つけたもの)。
//!
//! - 組の形の引数を取る閉包を `take_while` に渡す (`.take_while(|(_, x)| ..)`): flux-infer の
//!   projections.rs が「impossible case reached」で止まった (VirtualQuery の並びの長さ、vm.rs)。
//!   for 文と break で書く。

use crate::{Repo, Report, Rule};

/// 止まる書き方の印と、その理由。
const PATTERNS: [(&str, &str); 1] = [(".take_while(|(", "組の形の引数の閉包を take_while に渡すと Flux が ICE で止まる (for 文と break で書く)")];

/// 製品のクレートに、Flux が止まる書き方が無い。
pub fn flux_ice(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("crates/", ".rs") {
        if !path.contains("/src/") || path.starts_with("crates/sake-lint/") {
            continue;
        }
        for (at, line) in text.lines().enumerate() {
            for (mark, why) in PATTERNS {
                if line.contains(mark) {
                    report.add(path, at.saturating_add(1), why);
                }
            }
        }
    }
}

/// 自己試験: VirtualQuery の並びの長さを take_while で数える。
fn take_while_tuple(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/vm.rs", |text| format!("{text}\nfn broken(runs: &[(u32, bool)]) -> usize {{ runs.iter(){}_, kept)| *kept).count() }}\n", ".take_while(|("));
}

/// 自己試験の壊し方。
pub(crate) const BREAKS: [fn(&mut Repo); 1] = [take_while_tuple];

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "flux-ice",
    about: "製品のクレートに、篩型の検査器 (Flux) が内部の誤りで止まる書き方 (組の形の引数の閉包を take_while に渡す) を書かない",
    check: flux_ice,
    breaks: &BREAKS,
};
