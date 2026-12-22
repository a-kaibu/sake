//! 同じファイルで、同じ module の宣言か同じ `use` を二度書かない。
//!
//! 普通の構成なら rustc が止めるが、`#[cfg(kani)]` の付いたものは `cargo check`・試験・clippy のどれも読まない。main を取り込む
//! たびに、別の場所へ足した `#[cfg(kani)] mod proofs;` や証明のファイルの `use` が二重になり、Kani のジョブだけが建たなくなった。

use std::collections::BTreeMap;

use crate::child_uses::declared_module;
use crate::{Repo, Report, Rule};

/// 字下げの無い行が宣言するもの: module の名前か、一行で終わる `use` の全体。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Declared<'a> {
    Module(&'a str),
    Use(&'a str),
}

fn declared(line: &str) -> Option<Declared<'_>> {
    if !line.ends_with(';') {
        return None;
    }
    declared_module(line).map(Declared::Module).or_else(|| line.starts_with("use ").then_some(Declared::Use(line)))
}

/// 行の上に続く属性の並び。同じ module を構成ごとに別のファイルへ向ける (`#[cfg(a)]` と `#[cfg(not(a))]`) のは二重でない。
fn attributes<'a>(lines: &[&'a str], at: usize) -> Vec<&'a str> {
    lines.iter().take(at).rev().take_while(|line| line.starts_with("#[")).copied().collect()
}

fn declared_once(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("crates/", ".rs") {
        let lines: Vec<&str> = text.lines().collect();
        let mut seen: BTreeMap<(Declared<'_>, Vec<&str>), usize> = BTreeMap::new();
        for (at, line) in lines.iter().enumerate() {
            let Some(item) = declared(line) else { continue };
            let number = at.saturating_add(1);
            if let Some(first) = seen.insert((item, attributes(&lines, at)), number) {
                report.add(path, number, format!("`{line}` は {first} 行目にもある (cfg(kani) の中の二重は Kani のジョブだけが建たなくなる)"));
            }
        }
    }
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "declared-once",
    kind: crate::Kind::Structure,
    about: "同じファイルで同じ module の宣言と同じ use を二度書かない (cfg(kani) の中は普通のビルドが読まない)",
    check: declared_once,
    breaks: &[
        // 取り込みで二重になった証明の module。
        |repo| repo.edit("crates/sake/src/win/user32/paint.rs", |text| format!("{text}\n#[cfg(kani)]\nmod proofs;\n")),
        // 取り込みで二重になった証明のファイルの use。
        |repo| repo.edit("crates/sake/src/win/user32/class/proofs.rs", |text| {
            let line = "use crate::win::user32::usage::Usage;\n";
            text.replacen(line, &line.repeat(2), 1)
        }),
    ],
};

#[cfg(test)]
mod tests {
    use super::{Declared, attributes, declared};

    #[test]
    fn declarations_and_their_attributes_are_read() {
        assert_eq!(declared("mod proofs;"), Some(Declared::Module("proofs")));
        assert_eq!(declared("use super::Usage;"), Some(Declared::Use("use super::Usage;")));
        assert_eq!(declared("    use super::Usage;"), None);
        assert_eq!(declared("use super::{"), None);
        assert_eq!(declared("mod tests { fn helper() {} }"), None);
        assert_eq!(attributes(&["fn a() {}", "#[cfg(kani)]", "mod proofs;"], 2), ["#[cfg(kani)]"]);
    }
}
