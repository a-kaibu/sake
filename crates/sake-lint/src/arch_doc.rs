//! 規則 `architecture-doc`: docs/architecture.md の依存の表は architecture.toml から作る (レビュー 4db864a F10)。
//!
//! 設計文書が依存を手で書くと、ARCH001 が照合する表 (architecture.toml) と食い違う (文書は sake の依存を
//! kome と sake-cpu だけとしていたが、表は sake-guestmem・sake-meter・sake-crt なども許していた)。依存の正本は
//! architecture.toml だけにし、文書の表は印の間に生成する。`cargo run -q -p sake-lint -- architecture-doc` で書き直す。

use crate::arch::{self, ARCHITECTURE, Component};
use crate::{Repo, Report, Rule};

/// 設計文書。
pub(crate) const DOC: &str = "docs/architecture.md";
/// 生成する表の始まりの印。
const BEGIN: &str = "<!-- 生成: architecture.toml から `cargo run -q -p sake-lint -- architecture-doc` が書く。手で書き換えない -->";
/// 生成する表の終わりの印。
const END: &str = "<!-- 生成ここまで -->";

/// 表の欄に入れる文 (`|` と改行を表を壊さない形にする)。
fn cell(text: &str) -> String {
    text.replace('|', "\\|").replace('\n', " ")
}

/// 構成表から作る依存の表 (印を含む)。
fn rendered(components: &[Component]) -> String {
    let mut out = format!("{BEGIN}\n\n| crate | 役割 | 依存してよいもの (architecture.toml の dependencies) |\n| --- | --- | --- |\n");
    for component in components {
        let mut deps = if component.dependencies.is_empty() { "(なし)".to_owned() } else { component.dependencies.iter().map(|dep| format!("`{dep}`")).collect::<Vec<_>>().join("、") };
        for dep in &component.optional {
            deps.push_str(&format!("、`{dep}` (feature が選ぶときだけ)"));
        }
        out.push_str(&format!("| `{}` | {} | {} |\n", component.name, cell(&component.about), deps));
    }
    out.push('\n');
    out.push_str(END);
    out
}

/// 文書の印の間を構成表から作り直した全文。印が無ければ `None`。
fn regenerated(text: &str, components: &[Component]) -> Option<String> {
    let start = text.find(BEGIN)?;
    let end = text.get(start..)?.find(END)?.saturating_add(start).saturating_add(END.len());
    Some(format!("{}{}{}", text.get(..start)?, rendered(components), text.get(end..)?))
}

/// 構成表から作り直した設計文書。構成表を読めないか印が無ければ `None`。
#[must_use]
pub(crate) fn rewritten(repo: &Repo, report: &mut Report) -> Option<String> {
    let components = arch::components(repo, report);
    if components.is_empty() {
        return None;
    }
    regenerated(repo.text(DOC), &components)
}

/// 設計文書の依存の表は構成表と同じ。
fn architecture_doc(repo: &Repo, report: &mut Report) {
    let components = arch::components(repo, report);
    let text = repo.text(DOC);
    match regenerated(text, &components) {
        None => report.add(DOC, 1, format!("依存の表の印 ({BEGIN} と {END}) が無い")),
        Some(expected) if expected != text => {
            let line = text.find(BEGIN).map_or(1, |at| text.get(..at).map_or(1, |head| head.lines().count().saturating_add(1)));
            report.add(DOC, line, format!("依存の表が {ARCHITECTURE} と違う (cargo run -q -p sake-lint -- architecture-doc で書き直す)"));
        }
        Some(_) => {}
    }
}

/// 規則 architecture-doc と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "architecture-doc",
    kind: crate::Kind::Ledger,
    about: "docs/architecture.md の依存の表は architecture.toml から生成したものと同じ (依存の正本は構成表だけ)",
    check: architecture_doc,
    breaks: &[
        |repo| repo.edit(ARCHITECTURE, |text| text.replacen("\"sake-isa\", \"sake-meter\", ", "\"sake-isa\", \"sake-meter\", \"sake-ssa\", ", 1)),
        |repo| repo.edit(DOC, |text| text.replacen("| `sake` |", "| `sake` (kome と sake-cpu だけ) |", 1)),
        |repo| repo.edit(DOC, |text| text.replacen(END, "", 1)),
    ],
};
