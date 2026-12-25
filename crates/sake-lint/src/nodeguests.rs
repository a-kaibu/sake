//! Node の試験 (`crates/sake-node/tests/node.rs`) が動かすゲストは、その試験が自分で置く。
//!
//! `run(&dir, "x.exe", ..)` が読むファイルを試験が書かないと、前の実行が target/node-test に残した写しが
//! あるときだけ通り、まっさらな CI では ENOENT で落ちる (findfile.exe で起きた)。

use crate::{Repo, Report, Rule};

/// Node の試験。
const NODE: &str = "crates/sake-node/tests/node.rs";
/// 動かす呼び出しの始まり。
const RUNS: [&str; 2] = ["run(&dir, \"", "run_args(&dir, \""];

/// 動かす各々のゲストを、試験が置く (`("x.exe", ..)` か `dir.join("x.exe")`)。
pub fn node_guests(repo: &Repo, report: &mut Report) {
    let text = repo.text(NODE);
    for (number, line) in text.lines().enumerate() {
        for start in RUNS {
            let Some((_, rest)) = line.split_once(start) else { continue };
            let Some((exe, _)) = rest.split_once('"') else { continue };
            let placed = text.contains(&format!("(\"{exe}\", ")) || text.contains(&format!("dir.join(\"{exe}\"), "));
            if !placed {
                report.add(NODE, number.saturating_add(1), format!("{exe} を動かすが試験が置いていない (guests の表に足す)"));
            }
        }
    }
}

/// 自己試験: findfile.exe を表から外す。
pub(crate) fn unplaced(repo: &mut Repo) {
    repo.edit(NODE, |text| text.replacen("(\"findfile.exe\", sake_testkit::FINDFILE), ", "", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "node-guests",
    kind: crate::Kind::Structure,
    about: "Node の試験が動かすゲストは試験が自分で置く (前の実行の残りに頼らない)",
    check: node_guests,
    breaks: &[unplaced],
};
