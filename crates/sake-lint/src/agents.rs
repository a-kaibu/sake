//! AGENTS.md はビルドと検証の環境だけを書く (構造レビュー 86fb192 段階 5)。
//!
//! 実機で測った API の規則を AGENTS.md に足していくと、環境のメモと API の仕様が一つのファイルに混ざり、
//! 規則は実装からも探せない。規則は docs/measured/<DLL>.md に置き、AGENTS.md の節は [`SECTIONS`] だけにする。
//! 個々の golden (`guest/<名前>.golden` の形の説明は除く) を名指す行も規則の話なので置かない。

use crate::{Repo, Report, Rule};

/// 環境のメモ。
const AGENTS: &str = "AGENTS.md";
/// AGENTS.md に置ける節。
const SECTIONS: [&str; 2] = ["## ツールチェーン (動作検証済み)", "## 検証の流儀"];
/// 測った規則の置き場。
const MEASURED: &str = "docs/measured/";

/// 行が個々の golden (`<名>.golden`) を名指すか。
fn names_golden(line: &str) -> bool {
    line.match_indices(".golden").any(|(at, _)| line[..at].chars().next_back().is_some_and(|c| c.is_ascii_alphanumeric()))
}

/// AGENTS.md の節は環境のものだけで、個々の golden を名指さない。測った規則の置き場がある。
fn agents_env(repo: &Repo, report: &mut Report) {
    for (at, line) in repo.text(AGENTS).lines().enumerate() {
        let number = at.saturating_add(1);
        if line.starts_with("##") && !SECTIONS.contains(&line) {
            report.add(AGENTS, number, format!("AGENTS.md の節 「{line}」 は環境のものではない (測った規則は {MEASURED}<DLL>.md へ)"));
        }
        if names_golden(line) {
            report.add(AGENTS, number, format!("AGENTS.md が個々の golden を名指す (測った規則は {MEASURED}<DLL>.md へ)"));
        }
    }
    if repo.under(MEASURED, ".md").next().is_none() {
        report.add(AGENTS, 1, format!("測った規則の置き場 {MEASURED} が無い"));
    }
}

/// 規則 agents-env と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "agents-env",
    kind: crate::Kind::Structure,
    about: "AGENTS.md はビルドと検証の環境だけ (節は決まったものだけ、個々の golden を名指さない)。測った規則は docs/measured/<DLL>.md",
    check: agents_env,
    breaks: &[
        |repo| repo.append(AGENTS, "## DirectSound (dsound.golden で確定)\n"),
        |repo| repo.append(AGENTS, "- 再生位置は guest/dsound.golden のとおり\n"),
        |repo| {
            let measured: Vec<String> = repo.under(MEASURED, "").map(|(path, _)| path.to_owned()).collect();
            for path in measured {
                repo.remove(&path);
            }
        },
    ],
};
