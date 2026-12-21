//! 取り込みの衝突を解いた後に残るファイル (`*.orig`・`*.rej`、git mergetool の `*_BACKUP_*` など) を置かない。
//!
//! PR #119 で、main を取り込んだときの `docs/tests.txt.orig`・`crates/sake-lint/src/flux_ice.rs.orig`・
//! `crates/sake/src/run/metered.rs.orig` が三つも履歴に入った。

use crate::{Repo, Report, Rule};

/// 残り物の名前の終わり。
const ENDINGS: [&str; 2] = [".orig", ".rej"];
/// git mergetool が作る残り物の名前に含まれる印。
const MARKS: [&str; 4] = ["_BACKUP_", "_BASE_", "_LOCAL_", "_REMOTE_"];

/// 取り込みの残り物を置かない。
pub fn merge_leftovers(repo: &Repo, report: &mut Report) {
    for (path, _) in repo.under("", "") {
        let name = path.rsplit('/').next().unwrap_or(path);
        if ENDINGS.iter().any(|ending| name.ends_with(ending)) || MARKS.iter().any(|mark| name.contains(mark)) {
            report.add(path, 1, "取り込みの衝突を解いた後の残り物 (消す)");
        }
    }
}

/// 自己試験: 衝突を解いた後の .orig を残す。
pub(crate) fn orig_left(repo: &mut Repo) {
    repo.edit("docs/tests.txt.orig", |_| "sake::guests a::b\n".to_owned());
}

/// 自己試験: git mergetool の BACKUP を残す。
pub(crate) fn backup_left(repo: &mut Repo) {
    repo.edit("crates/sake/src/lib_BACKUP_1234.rs", |_| "fn main() {}\n".to_owned());
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "merge-leftovers",
    kind: crate::Kind::Structure,
    about: "取り込みの衝突を解いた後の残り物 (*.orig・*.rej・*_BACKUP_* など) を置かない",
    check: merge_leftovers,
    breaks: &[orig_left, backup_left],
};
