//! 週次の長い検査: fuzz の全ての対象と変異試験が週次のジョブで走り、結果が Issue になること。

use crate::{Repo, Report};

/// 週次のジョブ。
pub(crate) const WEEKLY: &str = ".github/workflows/weekly.yml";
/// fuzz の対象の表。
pub(crate) const FUZZ_MANIFEST: &str = "fuzz/Cargo.toml";
/// 変異試験の設定。
pub(crate) const MUTANTS: &str = ".cargo/mutants.toml";
/// 変異させる製品のコード。
const PRODUCTS: [&str; 4] = ["crates/sake-cpu/src/**/*.rs", "crates/sake/src/**/*.rs", "crates/sake-wasm/src/**/*.rs", "crates/sake-ssa/src/**/*.rs"];
/// 週次のジョブが走らせる段。
const STEPS: [&str; 3] = ["run: scripts/ci/fuzz.sh ${{ matrix.target }}", "run: scripts/ci/mutants.sh ${{ matrix.shard }}", "run: scripts/ci/weekly-report.sh"];

/// fuzz/Cargo.toml の [[bin]] の名前と道筋。
fn targets(manifest: &str) -> Vec<(String, String, usize)> {
    let mut found = Vec::new();
    let mut name = None;
    for (at, line) in manifest.lines().enumerate() {
        let value = |key: &str| line.strip_prefix(key).map(|rest| rest.trim().trim_matches('"').to_owned());
        if line == "[[bin]]" {
            name = None;
        } else if let Some(value) = value("name = ") {
            name = Some(value);
        } else if let (Some(path), Some(current)) = (value("path = "), name.as_ref()) {
            found.push((current.clone(), path, at.saturating_add(1)));
        }
    }
    found
}

/// 週次のジョブが fuzz の全ての対象と変異試験を走らせ、結果を Issue にする。
pub fn weekly_checks(repo: &Repo, report: &mut Report) {
    let weekly = repo.text(WEEKLY);
    if !weekly.contains("\n  schedule:\n") || !weekly.contains("    - cron: ") {
        report.add(WEEKLY, 1, "週次のジョブに schedule (cron) が無い");
    }
    for step in STEPS {
        if !weekly.contains(step) {
            report.add(WEEKLY, 1, format!("週次のジョブに `{step}` の段が無い"));
        }
    }
    let matrix = weekly.lines().find_map(|line| line.trim().strip_prefix("target: [")).and_then(|rest| rest.strip_suffix(']')).unwrap_or("");
    let listed: Vec<&str> = matrix.split(',').map(str::trim).filter(|name| !name.is_empty()).collect();
    let fuzz = targets(repo.text(FUZZ_MANIFEST));
    if fuzz.is_empty() {
        report.add(FUZZ_MANIFEST, 1, "fuzz の対象 ([[bin]]) が無い");
    }
    for (name, path, line) in &fuzz {
        if !repo.has(&format!("fuzz/{path}")) {
            report.add(FUZZ_MANIFEST, *line, format!("fuzz の対象 {name} のファイル fuzz/{path} が無い"));
        }
        if !listed.contains(&name.as_str()) {
            report.add(WEEKLY, 1, format!("fuzz の対象 {name} が週次のジョブの matrix.target に無い"));
        }
    }
    for name in &listed {
        if !fuzz.iter().any(|(known, _, _)| known == name) {
            report.add(WEEKLY, 1, format!("週次のジョブの matrix.target の {name} は fuzz/Cargo.toml に無い"));
        }
    }
    let mutants = repo.text(MUTANTS);
    for product in PRODUCTS {
        if !mutants.lines().any(|line| line.starts_with("examine_globs = ") && line.contains(&format!("\"{product}\""))) {
            report.add(MUTANTS, 1, format!("変異試験が {product} を変異させない (examine_globs)"));
        }
    }
}
