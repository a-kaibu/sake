//! 実行時 (sake) は翻訳器 (sake-wasm・sake-ssa) と Wasm の実行器 (sake-wasmi) に依存しない (構造レビュー
//! 86fb192 P1-6)。
//!
//! 翻訳したコードで動かす前段は、翻訳の統括を sake-jit の `Jit` に包んで実行統括へ注入する。sake が翻訳器を
//! 引くと、Node の Wasm にも翻訳器の型が入り、実行時と翻訳器の境が型の上から消える。ここは sake の
//! Cargo.toml の [dependencies]・[build-dependencies] と architecture.toml の sake の依存に翻訳器の crate が
//! 無いこと、crates/sake/src がそれらの道筋を書かないことを確かめる (dev-dependencies の試験は使ってよい)。

use crate::{Repo, Report, Rule};

/// sake の Cargo.toml。
const SAKE_MANIFEST: &str = "crates/sake/Cargo.toml";
/// 実行時が引かない crate。
const TRANSLATION: [&str; 3] = ["sake-wasm", "sake-ssa", "sake-wasmi"];

/// sake は翻訳器を引かない。
fn runtime_alone(repo: &Repo, report: &mut Report) {
    let manifest = repo.text(SAKE_MANIFEST);
    for section in ["dependencies", "build-dependencies"] {
        for (line, dep) in crate::rules::entries(manifest, section) {
            if TRANSLATION.contains(&dep.as_str()) {
                report.add(SAKE_MANIFEST, line, format!("[{section}] に翻訳器の {dep} がある (前段が sake-jit で注入する)"));
            }
        }
    }
    let mut found = Vec::new();
    for component in crate::arch::components(repo, report).into_iter().filter(|component| component.name == "sake") {
        found.extend(component.dependencies.iter().filter(|dep| TRANSLATION.contains(&dep.as_str())).map(|dep| (component.line, dep.clone())));
    }
    for (line, dep) in found {
        report.add("architecture.toml", line, format!("sake の依存に翻訳器の {dep} がある"));
    }
    for (path, text) in repo.under("crates/sake/src/", ".rs") {
        for (at, code) in text.lines().enumerate().map(|(at, line)| (at, line.split("//").next().unwrap_or(""))) {
            if let Some(name) = TRANSLATION.iter().find(|name| code.contains(&format!("{}::", name.replace('-', "_")))) {
                report.add(path, at.saturating_add(1), format!("実行時が翻訳器 {name} の道筋を書いている"));
            }
        }
    }
}

/// 規則 runtime-alone と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "runtime-alone",
    kind: crate::Kind::Structure,
    about: "実行時 (sake) は翻訳器 (sake-wasm・sake-ssa・sake-wasmi) に依存せず、翻訳の統括は前段が sake-jit で注入する",
    check: runtime_alone,
    breaks: &[
        |repo| repo.edit(SAKE_MANIFEST, |text| text.replacen("[dependencies]\n", "[dependencies]\nsake-wasm.workspace = true\n", 1)),
        |repo| repo.edit("architecture.toml", |text| text.replacen("\"sake-meter\", \"sha2\"]", "\"sake-meter\", \"sake-wasm\", \"sha2\"]", 1)),
        |repo| repo.append("crates/sake/src/run/executor.rs", "\nfn stats() -> Option<sake_wasm::dispatch::Limits> { None }\n"),
    ],
};
