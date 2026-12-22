//! CI の検査の台本 (`scripts/ci/` の .sh と .py) は、どれも CI のジョブか他の台本が使う。
//!
//! 書いただけでどこからも走らせない検査は、壊れても誰も気づかない (x86 の形式意味論との比較が、台本だけ main に入っていた)。

use crate::{Repo, Report};

/// CI の台本の置き場。
const SCRIPTS: &str = "scripts/ci/";
/// CI のジョブの置き場。
const WORKFLOWS: &str = ".github/workflows/";

/// どのジョブからも他の台本からも名前の出ない台本を報告する。
fn scripts_run(repo: &Repo, report: &mut Report) {
    let callers: Vec<(&str, &str)> = repo.under(WORKFLOWS, ".yml").chain(repo.under(SCRIPTS, ".sh")).chain(repo.under(SCRIPTS, ".py")).collect();
    for (path, _) in repo.under(SCRIPTS, ".sh").chain(repo.under(SCRIPTS, ".py")) {
        let name = path.rsplit('/').next().unwrap_or(path);
        let module = name.strip_suffix(".py").map(|module| format!("import {module}"));
        let used = |text: &str| code(text).any(|line| line.contains(name) || module.as_ref().is_some_and(|module| line.contains(module.as_str())));
        if !callers.iter().any(|(caller, text)| *caller != path && used(text)) {
            report.add(path, 1, format!("{WORKFLOWS} のどのジョブも、{SCRIPTS} の他の台本も {name} を使っていない (書いただけの検査は走らない)"));
        }
    }
}

/// コメントの行と、キャッシュの鍵に中身を混ぜるだけの行を除いた行。
fn code(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter(|line| !line.trim_start().starts_with('#') && !line.contains("hashFiles("))
}

/// 規則。
pub(crate) const RULE: crate::Rule = crate::Rule {
    id: "ci-scripts-run",
    kind: crate::Kind::Structure,
    about: "scripts/ci/ の台本はどれも CI のジョブか他の台本が使う (書いただけの検査は走らない)",
    check: scripts_run,
    breaks: &[
        |repo| repo.append("scripts/ci/forgotten.sh", "#!/bin/sh\ntrue"),
        |repo| repo.edit(".github/workflows/nightly.yml", |text| text.replace("run: scripts/ci/sail-x86.sh", "run: true # scripts/ci/sail-x86")),
        |repo| repo.edit(".github/workflows/nightly.yml", |text| text.replace("        run: scripts/ci/sail-x86.sh", "        # scripts/ci/sail-x86.sh\n        run: true")),
    ],
};
