//! 途中結果の置き場 (全部で 10 GB) には、組ごとに main の最も新しい一つだけを残す (.github/workflows/caches.yml、scripts/ci/cache_store.py)。
//!
//! main の run は毎回数 GB を新しい名前で残す。二、三回分で溢れ、置き場は最後に使った時刻の古い順に消すので、最も新しいものまで消えて
//! PR が全てを一から作っていた (2026-12-22、clippy が 60 秒でなく 145〜216 秒)。消す権限 (`actions: write`) は、PR のソースを走らせる run には
//! 渡さない。

use crate::{Repo, Report, Rule};

const WORKFLOWS: &str = ".github/workflows/";
const CACHES: &str = ".github/workflows/caches.yml";
const STORE: &str = "scripts/ci/cache_store.py";
/// main の CI の run が終わるたびに消す。
const PRUNED: [&str; 4] = [
    "  workflow_run:\n    workflows: [CI]\n    types: [completed]\n    branches: [main]\n",
    "\n  actions: write\n",
    "GH_TOKEN: ${{ github.token }}\n",
    "        run: python3 -B scripts/ci/cache_store.py prune\n",
];
/// 組の名前を取り出す式。
const GROUPED: &str = "GROUPS = re.compile(r\"(target-[a-z0-9-]+|maps)-\\d+|(v0-rust-.+)-[0-9a-f]+\")\n";
const MAY_DELETE: &str = "actions: write";

/// main の run の後に古い世代を消し、run の番号の付いた名前は全てどれかの組に入る。
fn cache_generations(repo: &Repo, report: &mut Report) {
    let mut rest = repo.text(CACHES);
    let ordered = PRUNED.iter().all(|step| rest.split_once(step).is_some_and(|(_, after)| {
        rest = after;
        true
    }));
    if !ordered || !repo.text(STORE).contains(GROUPED) {
        report.add(CACHES, 1, "main の run の後に、途中結果の古い世代を消さない (10 GB の置き場が二、三回分で溢れ、最も新しいものまで消えて PR が全てを一から作る)");
    }
    for (path, workflow) in repo.under(WORKFLOWS, ".yml") {
        for (line, text) in (1..).zip(workflow.lines()) {
            if path != CACHES && text.contains(MAY_DELETE) {
                report.add(path, line, format!("途中結果を消す権限は {CACHES} だけに渡す"));
            }
            let Some(name) = text.trim_start().strip_prefix("key: ").and_then(|key| key.strip_suffix("-${{ github.run_id }}")) else { continue };
            let grouped = name == "maps" || name.strip_prefix("target-").is_some_and(|job| !job.is_empty() && job.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-'));
            if !grouped {
                report.add(path, line, format!("run の番号の付いた途中結果 {name} の古い世代を、{STORE} が消さない (GROUPS に入らない名前)"));
            }
        }
    }
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "cache-generations",
    kind: crate::Kind::Structure,
    about: "途中結果の置き場には、組ごとに main の最も新しい一つだけを残す: main の CI の run が終わるたびに古い世代を消し、run の番号の付いた名前はどれも消す組に入り、消す権限は PR のソースを走らせる run に渡さない",
    check: cache_generations,
    breaks: &[
        |repo| repo.edit(CACHES, |text| text.replace("branches: [main]", "branches: [release]")),
        |repo| repo.edit(CACHES, |text| text.replace(MAY_DELETE, "actions: read")),
        |repo| repo.edit(STORE, |text| text.replace("target-[a-z0-9-]+", "target-[a-z]+")),
        |repo| repo.edit(crate::rules::CI, |text| text.replacen("actions: read", MAY_DELETE, 1)),
        |repo| repo.edit(crate::rules::CI, |text| text.replace("key: target-wasm-$", "key: wasm-target-$")),
    ],
};
