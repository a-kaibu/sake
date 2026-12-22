//! ゲストの関数の型の変換を、手元と CI の clang の版によらず同じに断る。
//!
//! 引数の型の違う関数の型への変換を `-Wextra` で断るかは clang の版で違う (18 は通し、CI の Windows の新しい版は断る)。手元で通ったゲストが
//! CI の Windows だけでビルドできなくなるので、どの版にもある `-Wcast-function-type-strict` をいつも渡す。

use crate::{Repo, Report, Rule};

/// ゲストをビルドする関数のファイル。
const COMPILE: &str = "crates/sake-guestbuild/src/lib.rs";
/// 渡す旗。
const FLAG: &str = "\"-Wcast-function-type-strict\",";

/// ゲストのビルドが旗を渡す。
fn guest_casts(repo: &Repo, report: &mut Report) {
    if !repo.text(COMPILE).contains(FLAG) {
        report.add(COMPILE, 1, "ゲストのビルドに -Wcast-function-type-strict が無い (関数の型の変換を断るかが clang の版で変わる)");
    }
}

/// 規則と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "guest-casts",
    kind: crate::Kind::Structure,
    about: "ゲストのビルドは -Wcast-function-type-strict を渡し、合わない関数の型への変換を clang の版によらず断る",
    check: guest_casts,
    breaks: &[|repo| repo.edit(COMPILE, |text| text.replace(FLAG, ""))],
};
