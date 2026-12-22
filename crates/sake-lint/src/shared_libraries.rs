//! 規則 `libraries-shared`: 実行ファイルの横の DLL の中身を、互換層が写して持たない。
//!
//! ホストは実行ファイルの横の DLL を全て読み、実行の終わりまで持つ。互換層がそれをもう一つ写して持つと、使わない DLL も含めて
//! 全ての DLL を実行の間ずっと二重に持つ (体験版 9ecf は 50 個・10 MB)。大きな元データへの参照を早く切り、小さな結果が
//! 巨大な領域を抱え込まないようにする Ekuma の方針の、sake での形: 中身は `Rc<[u8]>` で分け持ち、読み込むときにそこから
//! 読む。型 (`run::Library::bytes` が `Rc<[u8]>`、互換層の `Contents::Beside`) が写しを止め、ここは互換層の表を作る所が
//! `Rc::clone` で受け取ることを確かめる (写しの `to_vec` に戻さない)。

use crate::{Repo, Report, Rule};

const MODULES: &str = "crates/sake/src/win/modules.rs";
const OPTIONS: &str = "crates/sake/src/run/options.rs";
/// 互換層の表が横の DLL を受け取る式。
const SHARED: &str = "Contents::Beside(std::rc::Rc::clone(&library.bytes))";
/// 実行するものの DLL の中身の型。
const FIELD: &str = "pub bytes: std::rc::Rc<[u8]>,";

fn libraries_shared(repo: &Repo, report: &mut Report) {
    let modules = repo.text(MODULES);
    if !modules.contains(SHARED) {
        report.add(MODULES, 1, format!("互換層の表が実行ファイルの横の DLL を `{SHARED}` で受け取らない (中身を写して二重に持つ)"));
    }
    for (index, line) in modules.lines().enumerate() {
        if line.contains("library.bytes.to_vec()") || (line.contains("Cow<") && line.contains("[u8]")) {
            report.add(MODULES, index.saturating_add(1), "DLL の中身を写す (to_vec・Cow の Owned)。Rc で分け持つ");
        }
    }
    if !repo.text(OPTIONS).contains(FIELD) {
        report.add(OPTIONS, 1, format!("run::Library の中身が `{FIELD}` でない (互換層が写さずに分け持てない)"));
    }
}

/// 規則 libraries-shared と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "libraries-shared",
    kind: crate::Kind::Structure,
    about: "実行ファイルの横の DLL の中身は Rc<[u8]> でホストと互換層が分け持ち、互換層は写して持たない",
    check: libraries_shared,
    breaks: &[
        // 前のように写して持つ。
        |repo| repo.edit(MODULES, |text| text.replacen(SHARED, "Contents::Beside(library.bytes.to_vec().into())", 1)),
        // 実行するものが借りた切れ端を渡す (互換層は写すしかない)。
        |repo| repo.edit(OPTIONS, |text| text.replacen(FIELD, "pub bytes: &'a [u8],", 1)),
    ],
};
