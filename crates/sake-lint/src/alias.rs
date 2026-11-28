//! 別名の頁: kome のメモリの契約は、二つの仮想の頁が同じ実体を見せることを許す。仮想アドレスが
//! 重ならない書き込みも、前の読み出しの値を変えうる。
//!
//! 重複ロードの削減は、書き込みがあれば前の読み出しを全て忘れる (仮想アドレスの重なりで残すと、最適化の
//! 段の Wasm だけが古い値を返す。こたさんのレビュー §6 の再現)。翻訳の検証のメモリの模型も、仮想の頁から
//! 実体の頁への任意の対応を置く (置かないと、別名を越えた変換を同値と答える)。

use crate::{Repo, Report, Rule};

const DEDUPE: &str = "crates/sake-ssa/src/dedupe.rs";
const OUTCOME: &str = "crates/sake-ssa/src/smt/outcome.rs";

/// 守る約束 (行の断片) と、外したときに起きる誤り。
const KEEPS: [(&str, &str, &str); 3] = [
    (DEDUPE, "            Effect::Store { .. } => known.clear(),", "書き込みを越えて前の読み出しの値を使い、別名の頁へ書いた値を見落とす"),
    (OUTCOME, "(declare-fun frame ((_ BitVec 20)) (_ BitVec 20))", "メモリの模型が別名の頁を表さず、別名を越えた変換を同値と答える"),
    (OUTCOME, "(select {m} (phys (bvadd {addr}", "読み出しが仮想アドレスをそのまま実体の番地に使う"),
];

/// 削減が書き込みで読み出しを忘れ、模型が別名の頁を表す。
pub fn alias_safe(repo: &Repo, report: &mut Report) {
    for (path, keep, why) in KEEPS {
        if !repo.text(path).contains(keep) {
            report.add(path, 1, format!("`{keep}` が無い: {why}"));
        }
    }
    // 重なりで残す形 (`retain`) が戻ってこない。
    if repo.text(DEDUPE).contains("known.retain(") {
        report.add(DEDUPE, 1, "書き込みの後に前の読み出しを残している: 別名の頁なら重ならない仮想アドレスでも同じ実体を書く".to_owned());
    }
}

/// 自己試験の壊し方。
pub(crate) const BREAKS: [fn(&mut Repo); 3] = [retained, flat_model, flat_read];

/// 自己試験: 重ならない書き込みの前の読み出しを残す。
fn retained(repo: &mut Repo) {
    repo.edit(DEDUPE, |text| text.replace(&["Effect::Store { .. } => known", ".clear(),"].concat(), "Effect::Store { .. } => known.retain(|_| true),"));
}

/// 自己試験: 頁の対応を置かない。
fn flat_model(repo: &mut Repo) {
    repo.edit(OUTCOME, |text| text.replace(&["(declare-fun ", "frame"].concat(), "(declare-fun unused"));
}

/// 自己試験: 読み出しが仮想アドレスを番地に使う。
fn flat_read(repo: &mut Repo) {
    repo.edit(OUTCOME, |text| text.replace(&["(select {m} (phys ", "(bvadd {addr}"].concat(), "(select {m} ((bvadd {addr}"));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "alias-safe-loads",
    about: "重複ロードの削減は書き込みを越えない (別名の頁は同じ実体を書く)。翻訳の検証のメモリの模型は、仮想の頁から実体の頁への任意の対応 (別名) を置く",
    check: alias_safe,
    breaks: &BREAKS,
};
