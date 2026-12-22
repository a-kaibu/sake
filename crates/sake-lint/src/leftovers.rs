//! 取り込みの衝突を解いた後に残るファイル (`*.orig`・`*.rej`、git mergetool の `*_BACKUP_*` など) を置かない。
//!
//! PR #119 で、main を取り込んだときの `docs/tests.txt.orig`・`crates/sake-lint/src/flux_ice.rs.orig`・
//! `crates/sake/src/run/metered.rs.orig` が三つも履歴に入った。
//!
//! PR #103 では、手元で使った 40 MB の z3 の wheel がリポジトリの根に入り、どの checkout もそれを取ってきていた。道具の配布物は
//! 置かず、scripts/ci/z3.sh のように版を固定して取ってくる。

use crate::{Repo, Report, Rule};

/// 残り物の名前の終わり。
const ENDINGS: [&str; 2] = [".orig", ".rej"];
/// git mergetool が作る残り物の名前に含まれる印。
const MARKS: [&str; 4] = ["_BACKUP_", "_BASE_", "_LOCAL_", "_REMOTE_"];

/// 道具やライブラリの配布物の名前の終わり。
const PACKAGES: [&str; 15] = [".whl", ".zip", ".tar", ".gz", ".tgz", ".xz", ".zst", ".bz2", ".7z", ".deb", ".rpm", ".msi", ".so", ".a", ".jar"];

/// `path` が配布物の名前か。
pub(crate) fn packaged(path: &str) -> bool {
    PACKAGES.iter().any(|ending| path.ends_with(ending))
}

/// 取り込みの残り物と配布物を置かない。
pub fn merge_leftovers(repo: &Repo, report: &mut Report) {
    for (path, _) in repo.under("", "") {
        let name = path.rsplit('/').next().unwrap_or(path);
        if ENDINGS.iter().any(|ending| name.ends_with(ending)) || MARKS.iter().any(|mark| name.contains(mark)) {
            report.add(path, 1, "取り込みの衝突を解いた後の残り物 (消す)");
        }
        if packaged(path) {
            report.add(path, 1, "配布物を置いている (全ての checkout が取ってくる。scripts/ci で版を固定して取ってくる)");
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

/// 自己試験: 道具の配布物を根に置く。
pub(crate) fn package_left(repo: &mut Repo) {
    repo.edit("z3_solver-4.15.3-py3-none-any.whl", |_| String::new());
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "merge-leftovers",
    kind: crate::Kind::Structure,
    about: "取り込みの衝突を解いた後の残り物 (*.orig・*.rej・*_BACKUP_* など) と道具の配布物 (*.whl など) を置かない",
    check: merge_leftovers,
    breaks: &[orig_left, backup_left, package_left],
};
