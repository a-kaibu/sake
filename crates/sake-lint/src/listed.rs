//! 演算の一覧 (`ALL`) は列挙と一緒に `listed!` が作る。
//!
//! sake-ssa の `Bin::ALL`・`Un::ALL`・`Wide::ALL` は、SMT の式と評価が同じ意味であることを確かめる試験
//! (`smt_operations_mean_what_eval_computes`) と無作為なブロックの生成が回す一覧で、`Unlifted::ALL` は持ち上げない
//! 命令の台帳 (docs/ssa-ops.toml) と照らす一覧。手で書いた一覧は、種類を足して一覧に足し忘れても、足し忘れた
//! 種類の代わりに別の種類を二度書いても通り、その種類は試験にも台帳にも現れない。マクロ `listed!` は列挙の
//! 種類から一覧を作るので、その誤りを書けない。ここは、同じ crate の列挙の一覧を手で書くことを拒む。

use crate::{Repo, Report, Rule};

/// 見る crate。
const SSA_SRC: &str = "crates/sake-ssa/src/";
/// 一覧を作るマクロの在処。
const LIB_RS: &str = "crates/sake-ssa/src/lib.rs";

/// 手で書いた `pub const ALL: [Name; ..]` のうち、`Name` が同じ crate の列挙のもの。
pub fn all_listed(repo: &Repo, report: &mut Report) {
    if !repo.text(LIB_RS).contains("macro_rules! listed {") {
        report.add(LIB_RS, 1, "列挙と一覧を一緒に作るマクロ listed! が無い");
    }
    let enums: Vec<String> = repo
        .under(SSA_SRC, ".rs")
        .flat_map(|(_, text)| text.lines().filter_map(|line| line.trim_start().strip_prefix("pub enum ").and_then(|rest| rest.split([' ', '<', '{']).next()).map(str::to_owned)).collect::<Vec<_>>())
        .collect();
    for (path, text) in repo.under(SSA_SRC, ".rs") {
        for (at, line) in text.lines().enumerate() {
            let Some(name) = line.trim_start().strip_prefix("pub const ALL: [").and_then(|rest| rest.split(';').next()) else { continue };
            if !name.starts_with('$') && enums.iter().any(|known| known == name) {
                report.add(path, at.saturating_add(1), format!("列挙 {name} の一覧 ALL を手で書いている (listed! で列挙と一緒に作る。足し忘れや二度書きを書けなくする)"));
            }
        }
    }
}

/// 自己試験: 単項演算の一覧を手で書き、別の種類を二度書く。
fn hand_written_un(repo: &mut Repo) {
    repo.edit("crates/sake-ssa/src/ir/ops.rs", |text| text.replacen("impl Un {\n", "impl Un {\n    /// 全ての演算。\n    pub const ALL: [Un; 2] = [Un::Ctz, Un::Ctz];\n\n", 1));
}

/// 自己試験: 持ち上げない種類の一覧を手で書く。
fn hand_written_unlifted(repo: &mut Repo) {
    repo.append("crates/sake-ssa/src/support.rs", "impl Unlifted {\n    /// 全ての種類。\n    pub const ALL: [Unlifted; 1] = [Unlifted::Rotate];\n}");
}

/// 自己試験: マクロを消す。
fn no_macro(repo: &mut Repo) {
    repo.edit(LIB_RS, |text| text.replace("macro_rules! listed {", "macro_rules! gone {"));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "ssa-listed",
    kind: crate::Kind::Structure,
    about: "sake-ssa の列挙の一覧 (Bin::ALL・Un::ALL・Wide::ALL・Unlifted::ALL) は手で書かず、列挙と一緒にマクロ listed! が作る (SMT と評価の試験、持ち上げない命令の台帳が回す一覧に全ての種類が一度ずつ並ぶ)",
    check: all_listed,
    breaks: &[hand_written_un, hand_written_unlifted, no_macro],
};
