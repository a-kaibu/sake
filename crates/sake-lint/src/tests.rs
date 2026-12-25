//! 規則の自己試験の部品: 小さな見本のリポジトリを作り、一つの規則だけを当てる。

use std::path::Path;

use crate::{RULES, Repo, Report};

/// `files` (道筋と中身) だけの見本のリポジトリ。
pub(crate) fn sample(files: &[(&str, &str)]) -> Repo {
    let mut repo = Repo::default();
    for (path, text) in files {
        repo.put(path, (*text).to_owned());
    }
    repo
}

/// 見本 `files` に規則 `id` を当てて見つけた所 (`道筋:行`)。
pub(crate) fn found(id: &str, files: &[(&str, &str)]) -> Vec<String> {
    found_in(id, &sample(files))
}

/// `repo` に規則 `id` を当てて見つけた所 (`道筋:行`)。
pub(crate) fn found_in(id: &str, repo: &Repo) -> Vec<String> {
    let rule = RULES.iter().find(|rule| rule.id == id).unwrap();
    let mut report = Report::new(rule.id);
    (rule.check)(repo, &mut report);
    report.findings.iter().map(|finding| format!("{}:{}", finding.path, finding.line)).collect()
}

#[test]
fn the_repository_is_clean() {
    let findings = crate::run(&Repo::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")).unwrap());
    let shown: Vec<String> = findings.iter().map(|f| format!("{}:{}: [{}] {}", f.path, f.line, f.rule, f.message)).collect();
    assert!(findings.is_empty(), "違反がある:\n{}", shown.join("\n"));
}
