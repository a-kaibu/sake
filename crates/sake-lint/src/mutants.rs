//! 変異試験 (cargo-mutants) の範囲と、生き残ってよい変異の台帳。
//!
//! (変異させる範囲 `.cargo/mutants.toml` の `examine_globs` が製品の crate を全て含むことは weekly-checks が照合する。)
//! - docs/mutants-missed.txt は `ファイル<TAB>変異` の行を名前の順に並べ、ファイルは実在する。台帳と実際の生き残りの
//!   照合 (新しい生き残りと、捕まった台帳の行) は scripts/ci/mutants.py が変異試験を走らせるときに行う。

use crate::{Repo, Report, Rule};

/// 生き残ってよい変異の台帳。
const MISSED: &str = "docs/mutants-missed.txt";
/// 台帳と照合する道具。
const SCRIPT: &str = "scripts/ci/mutants.py";

/// PR ごとの差分の変異試験。
const CI: &str = ".github/workflows/ci.yml";
/// 週次の約束の関数の変異試験。
const WEEKLY: &str = ".github/workflows/weekly.yml";
/// 夜間の差分の変異試験。
const NIGHTLY: &str = ".github/workflows/nightly.yml";

/// 照合する道具を PR ごとと週次の CI が走らせ、台帳の行が整っている。
pub fn mutants_ledger(repo: &Repo, report: &mut Report) {
    for (workflow, step, why) in [
        (CI, "run: python3 scripts/ci/mutants.py pr \"$BASE\"", "PR の差分の行の変異 (30 件まで) を当てていない"),
        (NIGHTLY, "run: python3 scripts/ci/mutants.py diff \"$BASE\" ${{ matrix.shard }} \"$COUNT\"", "main に入った差分の行の変異を夜間に当てていない"),
        (CI, "run: python3 -B scripts/ci/mutants.py check", "台帳の形と、守る関数の書き方が cargo-mutants の名前に当たることを確かめていない"),
        (WEEKLY, "run: python3 scripts/ci/mutants.py guards ${{ matrix.shard }} 8", "docs/guards.toml の守る関数の変異を当てていない"),
        (WEEKLY, "          GUARDS_RESULT: ${{ needs.guards.result }}\n", "週次の報告へ守る関数の変異試験の結果を渡していない"),
    ] {
        if !repo.text(workflow).contains(step) {
            report.add(workflow, 1, why);
        }
    }
    if !repo.has(SCRIPT) {
        report.add(SCRIPT, 1, "台帳と生き残りを照合する道具が無い");
    }
    if !repo.has(MISSED) {
        report.add(MISSED, 1, "生き残ってよい変異の台帳が無い");
        return;
    }
    let mut previous: Option<&str> = None;
    for (at, row) in repo.text(MISSED).lines().enumerate() {
        let line = at.saturating_add(1);
        if row.is_empty() || row.starts_with('#') {
            continue;
        }
        match row.split_once('\t') {
            Some((file, what)) if !what.is_empty() && !what.contains('\t') => {
                if !repo.has(file) {
                    report.add(MISSED, line, format!("{file} が無い (変異の行を消す)"));
                }
            }
            _ => report.add(MISSED, line, "`ファイル<TAB>変異` の形でない"),
        }
        if previous.is_some_and(|before| before > row) {
            report.add(MISSED, line, "名前の順に並んでいない");
        }
        previous = Some(row);
    }
}

/// 自己試験: PR の差分の変異試験を外す。
fn no_pr(repo: &mut Repo) {
    repo.edit(CI, |text| text.replace(&["run: python3 scripts/ci/mutants.py p", "r"].concat(), "run: true"));
}

/// 自己試験: 夜間の差分の変異試験を外す。
fn no_diff(repo: &mut Repo) {
    repo.edit(NIGHTLY, |text| text.replace(&["run: python3 scripts/ci/mutants.py di", "ff"].concat(), "run: true"));
}

/// 自己試験: 守る関数の書き方の照合を外す。
fn no_check(repo: &mut Repo) {
    repo.edit(CI, |text| text.replace(&["run: python3 -B scripts/ci/mutants.py ch", "eck"].concat(), "run: true"));
}

/// 自己試験: 週次の守る関数の変異試験を外す。
fn no_guards(repo: &mut Repo) {
    repo.edit(WEEKLY, |text| text.replace(&["run: python3 scripts/ci/mutants.py gua", "rds"].concat(), "run: true"));
}

/// 自己試験: 照合する道具を消す。
fn no_script(repo: &mut Repo) {
    repo.remove(SCRIPT);
}

/// 自己試験: 無いファイルの行を足す。
fn gone_file(repo: &mut Repo) {
    repo.append(MISSED, "crates/sake/src/gone.rs\treplace f -> u32 with 0");
}

/// 自己試験: 順に並べない。
fn unsorted(repo: &mut Repo) {
    repo.append(MISSED, "crates/sake/src/lib.rs\tb\ncrates/sake/src/lib.rs\ta");
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "mutants-ledger",
    kind: crate::Kind::Ledger,
    about: "生き残った変異を照合する scripts/ci/mutants.py を PR ごと (差分の行の 30 件までと、守る関数の書き方の照合)・夜間 (main に入った差分の行)・週次 (docs/guards.toml の守る関数) の CI が走らせ、生き残ってよい変異の台帳 docs/mutants-missed.txt は実在するファイルの行を名前の順に並べる",
    check: mutants_ledger,
    breaks: &[no_pr, no_diff, no_check, no_guards, no_script, gone_file, unsorted],
};
