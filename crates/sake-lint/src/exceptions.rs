//! 規則の例外の台帳 (docs/exceptions.toml)。

use crate::{Repo, Report};

pub const EXCEPTIONS: &str = "docs/exceptions.toml";

/// 台帳の一つの例外。
#[derive(Debug, Default)]
pub struct Exception {
    pub line: usize,
    pub rule: String,
    pub location: String,
    pub omits: Vec<String>,
    pub reason: String,
    pub covered_by: Vec<String>,
}

/// 台帳を読む。複数行の配列 (`[` で始まり `]` で閉じる) を一つの値として扱う。
pub fn exceptions(repo: &Repo, report: &mut Report) -> Vec<Exception> {
    let mut out: Vec<Exception> = Vec::new();
    let mut pending: Option<(String, String, usize)> = None;
    for (at, raw) in repo.text(EXCEPTIONS).lines().enumerate() {
        let line_no = at.saturating_add(1);
        let line = raw.trim();
        if let Some((key, mut value, start)) = pending.take() {
            value.push_str(line);
            if line.ends_with(']') {
                set(out.last_mut(), &key, &value, start, report);
            } else {
                pending = Some((key, value, start));
            }
            continue;
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "[[exception]]" {
            out.push(Exception { line: line_no, ..Exception::default() });
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            report.add(EXCEPTIONS, line_no, "読めない行 (`key = value` でない)");
            continue;
        };
        let (key, value) = (key.trim().to_owned(), value.trim().to_owned());
        if value.starts_with('[') && !value.ends_with(']') {
            pending = Some((key, value, line_no));
        } else {
            set(out.last_mut(), &key, &value, line_no, report);
        }
    }
    out
}

fn set(current: Option<&mut Exception>, key: &str, value: &str, line: usize, report: &mut Report) {
    let Some(current) = current else {
        report.add(EXCEPTIONS, line, "[[exception]] の外の項目");
        return;
    };
    let text = || value.trim_matches('"').to_owned();
    match key {
        "rule" => current.rule = text(),
        "location" => current.location = text(),
        "reason" => current.reason = text(),
        "omits" => current.omits = list(value),
        "covered_by" => current.covered_by = list(value),
        other => report.add(EXCEPTIONS, line, format!("知らない項目 `{other}`")),
    }
}

fn list(value: &str) -> Vec<String> {
    value
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .map(|item| item.trim().trim_matches('"').to_owned())
        .filter(|item| !item.is_empty())
        .collect()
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
