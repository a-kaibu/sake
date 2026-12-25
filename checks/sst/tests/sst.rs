//! 80386 の実モードの記録と、sake-cpu のセグメントのある実行の比較。
//!
//! 記録は build.sh が target/sst へ置く。`SST_RECORDS` で別のディレクトリ (全ての記録) を、`SST_ONLY` で
//! ファイルの名前 (`F7.6` など、コンマ区切り) を選ぶ。known.tsv は、80386 だけのふるまいと分かっている記録の一覧で、
//! そこに無い違いも、そこにあるのに同じになった記録も、失敗である。

use sst::run::{Machine, Outcome, check};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// 80386 の実モードの記録のファイルの数。
const FILES: usize = 941;
/// 一つのファイルで見せる違いの数。
const SHOWN: usize = 5;

/// known.tsv の (ファイル、番号)。
fn known() -> BTreeSet<(String, u32)> {
    let lines = include_str!("../known.tsv").lines().filter(|line| !line.starts_with('#'));
    lines
        .map(|line| {
            let mut columns = line.split('\t');
            let (Some(file), Some(index), Some(reason), None) = (columns.next(), columns.next(), columns.next(), columns.next()) else {
                panic!("known.tsv: 欄が三つでない: {line}")
            };
            assert!(!reason.is_empty(), "known.tsv: 理由が無い: {line}");
            (file.to_owned(), index.parse().unwrap_or_else(|why| panic!("known.tsv: {line}: {why}")))
        })
        .collect()
}

fn compare(known: &BTreeSet<(String, u32)>, machine: &mut Machine, name: &str, path: &Path) -> Result<(), String> {
    let tests = sst::moo::tests(&sst::records::read(path)?).ok_or_else(|| format!("{name}: 形式に合わない"))?;
    let mut same = 0usize;
    let mut wrong = Vec::new();
    for test in &tests {
        let listed = known.contains(&(name.to_owned(), test.index));
        let heading = format!("{name} の {} 番、{} {:02x?}", test.index, test.name, test.bytes);
        match check(machine, test) {
            Outcome::Same if listed => wrong.push(format!("{heading}: 実機と同じになった (known.tsv から外す)")),
            Outcome::Same => same += 1,
            Outcome::Different(why) if !listed => wrong.push(format!("{heading}: {why}")),
            Outcome::Different(_) | Outcome::Unspecified(_) => {}
        }
    }
    // 仕様が結果を定めていない記録は、最も多い SHLD・SHRD でも半分に満たない。
    if same * 2 < tests.len() {
        wrong.push(format!("{name}: {} 個のうち {same} 個しか実機と同じと確かめていない", tests.len()));
    }
    if wrong.is_empty() {
        return Ok(());
    }
    let count = wrong.len();
    wrong.truncate(SHOWN);
    Err(format!("{name}: {count} 件\n{}", wrong.join("\n")))
}

#[test]
fn real_mode_records_match_the_80386() {
    let default = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/sst/sample");
    let dir = std::env::var_os("SST_RECORDS").map_or(default, PathBuf::from);
    let mut files = sst::records::files(&dir).unwrap_or_else(|why| panic!("{why} (sh checks/sst/build.sh が記録を置く)"));
    assert_eq!(files.len(), FILES, "{} の記録のファイルの数", dir.display());
    if let Ok(only) = std::env::var("SST_ONLY") {
        files.retain(|(name, _)| only.split(',').any(|wanted| wanted == name));
    }
    let known = known();
    let done = sst::records::each(&files, Machine::default, |machine, name, path| compare(&known, machine, name, path));
    if let Err(why) = done {
        panic!("{why}");
    }
}
