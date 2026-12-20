//! 規則 `test-targets-unique`: 結合試験の名前 (`crates/<crate>/tests/<名前>.rs` か `tests/<名前>/main.rs`) は
//! workspace の中で一つずつで、CI の試験の分け方 ([`PLAN`]) にちょうど一度ずつ載る。
//!
//! CI の試験の分け方 (scripts/ci/test_shards.py) は結合試験を名前で引くので、二つの crate に同じ名前の結合試験が
//! あるか、分け方に載っていない結合試験があると、CI の全ての shard が始まる前に落ちる。手元の `cargo test` では
//! 気づかないので、ここで止める。

use std::collections::BTreeMap;

use crate::{Repo, Report, Rule};

/// CI の試験の分け方 (結合試験の名前を四つの組に分けた表)。
const PLAN: &str = "scripts/ci/test_shards.toml";

/// 分け方に載った名前 (`"名前"` の形の語) と、その行。
fn planned(text: &str) -> Vec<(&str, usize)> {
    let mut out = Vec::new();
    for (at, line) in text.lines().enumerate() {
        if line.trim_start().starts_with('#') {
            continue;
        }
        for (index, part) in line.split('"').enumerate() {
            if index % 2 == 1 {
                out.push((part, at.saturating_add(1)));
            }
        }
    }
    out
}

/// 結合試験の名前 (結合試験のファイルでなければ `None`)。
fn target_name(path: &str) -> Option<&str> {
    let rest = path.strip_prefix("crates/")?;
    let (_, tail) = rest.split_once("/tests/")?;
    match tail.split_once('/') {
        None => tail.strip_suffix(".rs"),
        Some((dir, "main.rs")) => Some(dir),
        Some(_) => None,
    }
}

/// 同じ名前の結合試験が二つ以上の所にあれば違反。
fn test_targets_unique(repo: &Repo, report: &mut Report) {
    let mut seen: BTreeMap<&str, &str> = BTreeMap::new();
    for (path, _) in repo.under("crates/", ".rs") {
        let Some(name) = target_name(path) else { continue };
        if let Some(first) = seen.insert(name, path) {
            report.add(path, 1, format!("結合試験の名前 `{name}` が {first} と重なる (CI の試験の分け方が名前で引けない)"));
        }
    }
    let plan = planned(repo.text(PLAN));
    for (name, path) in &seen {
        let times = plan.iter().filter(|(planned, _)| planned == name).count();
        if times != 1 {
            report.add(path, 1, format!("結合試験 `{name}` が {PLAN} に {times} 回載っている (ちょうど一度)"));
        }
    }
    for (name, line) in plan {
        if !seen.contains_key(name) {
            report.add(PLAN, line, format!("`{name}` という結合試験が無い"));
        }
    }
}

/// 規則 test-targets-unique と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "test-targets-unique",
    kind: crate::Kind::Structure,
    about: "結合試験の名前 (tests/<名前>.rs か tests/<名前>/main.rs) は workspace の中で一つずつで、scripts/ci/test_shards.toml にちょうど一度ずつ載る (CI の試験の分け方が名前で引く)",
    check: test_targets_unique,
    breaks: &[
        // 別の crate に同じ名前の結合試験のファイルを足す。
        |repo| repo.edit("crates/sake-wasmi/tests/link.rs", |_| "#[test]\nfn x() {}\n".to_owned()),
        // 別の crate に同じ名前の結合試験のディレクトリを足す。
        |repo| repo.edit("crates/sake-wasmi/tests/differential/main.rs", |_| "#[test]\nfn x() {}\n".to_owned()),
        // 分け方に載っていない結合試験を足す。
        |repo| repo.edit("crates/sake-wasmi/tests/unplanned.rs", |_| "#[test]\nfn x() {}\n".to_owned()),
        // 分け方に無い名前を載せる。
        |repo| repo.edit(PLAN, |text| text.replacen("\"rebuild\",", "\"rebuild\", \"gone\",", 1)),
    ],
};
