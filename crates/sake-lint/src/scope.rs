//! 検査の範囲: ワークスペースの外の unsafe と、篩型の検査を外す属性。

use std::collections::BTreeSet;

use crate::rules::{CI, CPU_MANIFEST};
use crate::{Repo, Report, arch, exceptions};

/// ワークスペースの外 (checks/) の unsafe は、docs/exceptions.toml の例外がある所だけ。
pub fn unsafe_outside(repo: &Repo, report: &mut Report) {
    let ledger = exceptions::exceptions(repo, report);
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for (path, text) in repo.under("checks/", ".rs") {
        let Some(dir) = path.splitn(3, '/').take(2).reduce(|_, name| name).map(|name| format!("checks/{name}")) else { continue };
        let uses = arch::code_lines(text).any(|(_, code)| code.split(|c: char| !c.is_alphanumeric() && c != '_').any(|word| word == "unsafe"));
        if !uses {
            continue;
        }
        seen.insert(dir.clone());
        if exceptions::find(&ledger, "ARCH005-unsafe", &dir).is_none() {
            report.add(path, 1, format!("unsafe: {dir} は docs/exceptions.toml に ARCH005-unsafe の例外が無い"));
        }
    }
    for exception in ledger.iter().filter(|exception| exception.rule == "ARCH005-unsafe") {
        if exception.location.starts_with("checks/") && !seen.contains(&exception.location) {
            report.add(exceptions::EXCEPTIONS, exception.line, format!("{} はもう unsafe を使わない (例外を消す)", exception.location));
        }
    }
}

/// 篩型の検査の範囲。
pub fn flux_scope(repo: &Repo, report: &mut Report) {
    if !repo.text(CI).contains("run: scripts/ci/flux.sh") {
        report.add(CI, 1, "CI に scripts/ci/flux.sh を走らせるジョブが無い");
    }
    if !repo.text(CPU_MANIFEST).contains("[package.metadata.flux]\nenabled = true") {
        report.add(CPU_MANIFEST, 1, "sake-cpu で Flux の検査を有効にする ([package.metadata.flux] enabled = true)");
    }
    let ledger = exceptions::exceptions(repo, report);
    for (path, text) in repo.under("crates/", ".rs") {
        for (line, code) in arch::code_lines(text) {
            let skips = ["flux_rs::trusted", "flux_rs::ignore", "flux::trusted", "flux::ignore"].iter().any(|attr| code.contains(attr));
            if skips && exceptions::find(&ledger, "flux-scope", path).is_none() {
                report.add(path, line, "Flux の検査を外す属性: docs/exceptions.toml に flux-scope の例外が無い");
            }
        }
    }
}
