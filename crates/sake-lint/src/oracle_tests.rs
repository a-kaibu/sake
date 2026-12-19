//! 実機との差分試験 (checks/x86-oracle) の試験の一覧 docs/oracle-tests.toml。
//!
//! 差分試験は CI の oracle のジョブだけが走り、変異試験も届かない。試験を黙って消したり名前を変えたりすると
//! 実機との比べ方が減ったことに誰も気づかないので、一覧に載せ、CI (scripts/ci/oracle.sh) が走った試験と照らす。
//! ここは、一覧の試験 (`モジュール::名前`、モジュールの無い名前は tests/oracle.rs) が試験の関数として実在し、
//! 一覧が名前の順に並ぶことを確かめる。

use serde::Deserialize;

use crate::doc::{self, Spanned};
use crate::{Repo, Report, Rule};

/// 試験の一覧。
const LEDGER: &str = "docs/oracle-tests.toml";

/// 一覧の全体。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct OracleTests {
    /// 試験の名前 (`モジュール::名前`)。名前の順。
    tests: Vec<Spanned<String>>,
}
/// 差分試験の試験のファイルの置き場。
const TESTS: &str = "checks/x86-oracle/tests/";

/// 一覧の試験は全て試験の関数として実在し、一覧は名前の順。
fn oracle_tests(repo: &Repo, report: &mut Report) {
    let Some(ledger) = doc::load::<OracleTests>(repo, LEDGER, report) else { return };
    let rows: Vec<(usize, &str)> = ledger.value.tests.iter().map(|row| (ledger.line(row), row.get_ref().as_str())).collect();
    if rows.is_empty() {
        report.add(LEDGER, 1, "差分試験の一覧が空");
    }
    for pair in rows.windows(2) {
        if let [(_, before), (at, after)] = pair
            && before >= after
        {
            report.add(LEDGER, *at, format!("`{after}` が名前の順に並んでいない"));
        }
    }
    for (at, row) in rows {
        let (file, name) = match row.rsplit_once("::") {
            Some((module, name)) => (format!("{TESTS}oracle/{module}.rs"), name),
            None => (format!("{TESTS}oracle.rs"), row),
        };
        let declared = repo.has(&file) && repo.text(&file).lines().any(|line| line.trim_start().strip_prefix("fn ").is_some_and(|rest| rest.strip_prefix(name).is_some_and(|after| after.starts_with('('))));
        if !declared {
            report.add(LEDGER, at, format!("試験 `{row}` が {file} に無い"));
        }
    }
}

/// 自己試験: 一覧の試験の名前を変える。
fn renamed(repo: &mut Repo) {
    repo.edit("checks/x86-oracle/tests/oracle/x87.rs", |text| text.replace("fn d9_register_instructions_match_the_real_cpu(", "fn d9_gone("));
}

/// 自己試験: 一覧の順を崩す。
fn unsorted(repo: &mut Repo) {
    repo.edit(LEDGER, |text| text.replace("]", "    \"ieee::comparisons_match_the_cpu\",\n]"));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "oracle-tests",
    kind: crate::Kind::Ledger,
    about: "実機との差分試験 (checks/x86-oracle) の試験は docs/oracle-tests.toml に名前の順に載り、どれも実在する (CI が走った試験と照らす)",
    check: oracle_tests,
    breaks: &[renamed, unsorted],
};
