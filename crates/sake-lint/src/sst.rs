//! セグメントのある実行 (crates/sake-cpu/src/segmented) は 80386 の記録 (checks/sst) と比べ続ける。
//!
//! 16 ビットのコードを実機で動かして比べる所は CI に無く、記録との比較がただ一つの実機との照合である。CI から
//! 外すか、比べる欄を減らすか、違いを known.tsv へ黙って足すと、命令の意味の誤りが見えなくなる。

use crate::{Repo, Report, Rule};

const KNOWN: &str = "checks/sst/known.tsv";
const RUN_RS: &str = "checks/sst/src/run.rs";
const CI: &str = ".github/workflows/ci.yml";
const NIGHTLY: &str = ".github/workflows/nightly.yml";
/// CI が比較を動かす行。
const RUN: &str = "cargo test --release --locked --manifest-path checks/sst/Cargo.toml";
/// 夜間が全ての記録を置く行。
const FULL: &str = "sh checks/sst/build.sh full";
/// known.tsv の行の数の上限 (減らす一方)。
const KNOWN_ROWS: usize = 35;
/// 比べる欄: 汎用レジスタ・セグメント・EIP・フラグ・例外・メモリ。
const FIELDS: [&str; 6] = ["for (slot, name) in GENERAL {\n        differ(", "for (slot, name) in SEGMENTS {\n        differ(", "differ(\"Eip\"", "differ(\"Flags\"", "test.exception.map(", "test.after.ram.iter()"];

/// 記録との比較が CI と夜間で走り、比べる欄と既知の違いの数が緩んでいない。
pub fn sst_compares(repo: &Repo, report: &mut Report) {
    if !repo.text(CI).contains(RUN) {
        report.add(CI, 1, format!("CI が 80386 の記録との比較を動かしていない (`{RUN}` が無い)"));
    }
    for line in [FULL, RUN] {
        if !repo.text(NIGHTLY).contains(line) {
            report.add(NIGHTLY, 1, format!("夜間が 80386 の全ての記録との比較を動かしていない (`{line}` が無い)"));
        }
    }
    let run = repo.text(RUN_RS);
    for field in FIELDS {
        if !run.contains(field) {
            report.add(RUN_RS, 1, format!("比べる欄が減っている (`{field}` が無い)"));
        }
    }
    let rows = repo.text(KNOWN).lines().filter(|line| !line.starts_with('#')).count();
    if rows > KNOWN_ROWS {
        report.add(KNOWN, 1, format!("実機との違いが {rows} 件ある (上限 {KNOWN_ROWS})。実行器を直す"));
    }
}

/// 自己試験の壊し方。
pub(crate) const BREAKS: [fn(&mut Repo); 4] = [no_job, sampled_nightly, unread_flags, new_difference];

/// 自己試験: CI から外す。
fn no_job(repo: &mut Repo) {
    repo.edit(CI, |text| text.replace(RUN, "true"));
}

/// 自己試験: 夜間も標本だけにする。
fn sampled_nightly(repo: &mut Repo) {
    repo.edit(NIGHTLY, |text| text.replace(FULL, "sh checks/sst/build.sh"));
}

/// 自己試験: フラグを比べない。
fn unread_flags(repo: &mut Repo) {
    repo.edit(RUN_RS, |text| text.replace(&["differ(\"Fla", "gs\""].concat(), "ignore(\"Flags\""));
}

/// 自己試験: 違いを一覧へ足す。
fn new_difference(repo: &mut Repo) {
    repo.append(KNOWN, "00\t1\t理由\n");
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "sst-compares",
    kind: crate::Kind::Ledger,
    about: "セグメントのある実行を 80386 の記録と CI (標本) と夜間 (全て) で比べ、比べる欄を減らさず、既知の違いを増やさない",
    check: sst_compares,
    breaks: &BREAKS,
};
