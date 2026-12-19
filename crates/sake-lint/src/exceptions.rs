//! 規則の例外の台帳 (docs/exceptions.toml)。

use serde::Deserialize;

use crate::doc::{self, Spanned};
use crate::{Repo, Report};

pub const EXCEPTIONS: &str = "docs/exceptions.toml";

/// 台帳の一つの例外。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Exception {
    /// 見出し (`[[exception]]`) の行。読んだ後に埋める。
    #[serde(skip)]
    pub line: usize,
    pub rule: String,
    pub location: String,
    #[serde(default)]
    pub omits: Vec<String>,
    pub reason: String,
    #[serde(default)]
    pub covered_by: Vec<String>,
}

/// 台帳の全体。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Ledger {
    #[serde(default)]
    exception: Vec<Spanned<Exception>>,
}

/// 台帳を読む。読めなければ報告して空。
pub fn exceptions(repo: &Repo, report: &mut Report) -> Vec<Exception> {
    let Some(ledger) = doc::load::<Ledger>(repo, EXCEPTIONS, report) else { return Vec::new() };
    ledger.value.exception.iter().map(|entry| Exception { line: ledger.line(entry), ..entry.get_ref().clone() }).collect()
}

/// `rule` を `location` で外す例外。
pub fn find<'a>(all: &'a [Exception], rule: &str, location: &str) -> Option<&'a Exception> {
    all.iter().find(|exception| exception.rule == rule && exception.location == location)
}

/// 台帳の各項目が、理由と実在する代わりの確かめ方を持つこと。
pub fn ledger(repo: &Repo, report: &mut Report) {
    let known: Vec<&str> = crate::RULES.iter().map(|rule| rule.id).collect();
    for exception in exceptions(repo, report) {
        let at = exception.line;
        if !known.contains(&exception.rule.as_str()) {
            report.add(EXCEPTIONS, at, format!("知らない規則 `{}`", exception.rule));
        }
        let place = exception.location.split('#').next().unwrap_or("");
        let location_exists =
            repo.has(place) || repo.under(place, "").any(|(path, _)| path.starts_with(&format!("{place}/")));
        if exception.location.is_empty() || !location_exists {
            report.add(EXCEPTIONS, at, format!("場所 `{}` が無い", exception.location));
        }
        if exception.reason.is_empty() {
            report.add(EXCEPTIONS, at, "理由 (reason) が無い");
        }
        if exception.covered_by.is_empty() {
            report.add(EXCEPTIONS, at, "代わりに確かめる試験・証明 (covered_by) が無い");
        }
        for cover in &exception.covered_by {
            // 試験の識別 (`crate::binary module::name`、macro が作る試験も) は docs/tests.txt で引く。
            if cover.contains(' ') {
                if !repo.text(crate::scope::TESTS_TXT).lines().any(|line| line == cover) {
                    report.add(EXCEPTIONS, at, format!("試験 `{cover}` が {} に無い", crate::scope::TESTS_TXT));
                }
                continue;
            }
            let Some((path, function)) = cover.split_once('#') else {
                report.add(EXCEPTIONS, at, format!("`{cover}` は `ファイル#関数名` でない"));
                continue;
            };
            let defined = repo.text(path).lines().any(|line| {
                line.trim_start().strip_prefix("fn ").or_else(|| line.trim_start().strip_prefix("pub fn ")).is_some_and(
                    |rest| rest.split(['(', '<']).next() == Some(function),
                )
            });
            if !defined {
                report.add(EXCEPTIONS, at, format!("`{cover}`: {path} に fn {function} が無い"));
            }
        }
        if exception.rule == "required-lints" && exception.omits.is_empty() {
            report.add(EXCEPTIONS, at, "required-lints の例外は外す lint (omits) を書く");
        }
    }
}
