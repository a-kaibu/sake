//! 規則 `workspace-features`: 外の crate の feature はワークスペースの Cargo.toml だけで選ぶ。
//!
//! cargo は、全ての crate の試験を一緒にビルドすると feature を足し合わせる。一つの crate が自分の Cargo.toml で足した feature は
//! 他の crate の試験の相手も変える (sake-macho が `object` に `unaligned` を足すと、sake の PE の試験の `object` が拒むはずのファイルを読んだ)。
//! しかも、その crate だけの試験では見えない。

use crate::{Repo, Report, Rule};

/// 規則の検査。
fn chosen_once(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("crates/", "/Cargo.toml") {
        // `名前 = { workspace = true, features = [..] }` と `[dependencies.名前]` の節のどちらも見る。
        let mut inherited = false;
        for (at, line) in text.lines().enumerate().filter(|(_, line)| !line.trim_start().starts_with('#')) {
            let line = line.replace(' ', "");
            if line.starts_with('[') {
                inherited = false;
            }
            let inherits = line.contains("workspace=true");
            inherited |= inherits && line.starts_with("workspace=");
            if line.contains("features=[") && (inherits || inherited) {
                report.add(path, at.saturating_add(1), "ワークスペースの依存に feature を足さない (他の crate の試験にも効く。要るならワークスペースの Cargo.toml に書く)");
            }
        }
    }
}

/// 規則 workspace-features と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "workspace-features",
    kind: crate::Kind::Structure,
    about: "crate の Cargo.toml は、ワークスペースの依存に feature を足さない (feature は一緒にビルドする全ての crate に効くので、ワークスペースの Cargo.toml だけで選ぶ)",
    check: chosen_once,
    breaks: &[
        |repo| repo.edit("crates/sake-macho/Cargo.toml", |text| text.replace("object.workspace = true", "object = { workspace = true, features = [\"unaligned\"] }")),
        |repo| repo.append("crates/sake-macho/Cargo.toml", "[target.'cfg(unix)'.dependencies.object]\nworkspace = true\nfeatures = [\"unaligned\"]"),
    ],
};
