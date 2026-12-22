//! 同じファイルで、同じ module の宣言か同じ `use` を二度書かず、二つの `use` で同じ名前を持ち込まない。
//!
//! 普通の構成なら rustc が止めるが、`#[cfg(kani)]` の付いたものは `cargo check`・試験・clippy のどれも読まない。main を取り込む
//! たびに、別の場所へ足した `#[cfg(kani)] mod proofs;` や証明のファイルの `use` が二重になり、Kani のジョブだけが建たなくなった。

use std::collections::BTreeMap;

use crate::child_uses::declared_module;
use crate::{Repo, Report, Rule};

/// `use` の木 `tree` (`parent` はその手前の名前) がファイルに持ち込む名前。`*` と `as _` は名前を持ち込まない。
fn imported(parent: &str, tree: &syn::UseTree, names: &mut Vec<String>) {
    let name = |ident: &syn::Ident| if ident == "self" { parent.to_owned() } else { ident.to_string() };
    match tree {
        syn::UseTree::Path(path) => imported(&path.ident.to_string(), &path.tree, names),
        syn::UseTree::Name(leaf) => names.push(name(&leaf.ident)),
        syn::UseTree::Rename(leaf) => names.extend((leaf.rename != "_").then(|| leaf.rename.to_string())),
        syn::UseTree::Glob(_) => {}
        syn::UseTree::Group(group) => group.items.iter().for_each(|item| imported(parent, item, names)),
    }
}

/// 一行の `use` の持ち込む名前 (`use` でなければ空)。
fn imported_names(line: &str) -> Vec<String> {
    let mut names = Vec::new();
    if let (Some(Declared::Use(_)), Ok(item)) = (declared(line), syn::parse_str::<syn::ItemUse>(line)) {
        imported("", &item.tree, &mut names);
    }
    names
}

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
        let mut names: BTreeMap<(String, Vec<&str>), usize> = BTreeMap::new();
        for (at, line) in lines.iter().enumerate() {
            let Some(item) = declared(line) else { continue };
            let number = at.saturating_add(1);
            for name in imported_names(line) {
                match names.insert((name.clone(), attributes(&lines, at)), number) {
                    Some(first) if lines.get(first.saturating_sub(1)) != Some(line) => {
                        report.add(path, number, format!("`{name}` は {first} 行目の use も持ち込む (cfg(kani) の中の二重は Kani のジョブだけが建たなくなる)"));
                    }
                    Some(_) | None => {}
                }
            }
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
    about: "同じファイルで同じ module の宣言と同じ use を二度書かず、二つの use で同じ名前を持ち込まない (cfg(kani) の中は普通のビルドが読まない)",
    check: declared_once,
    breaks: &[
        // 取り込みで二重になった証明の module。
        |repo| repo.edit("crates/sake/src/win/user32/paint.rs", |text| format!("{text}\n#[cfg(kani)]\nmod proofs;\n")),
        // 取り込みで二重になった証明のファイルの use。
        |repo| repo.edit("crates/sake/src/win/user32/class/proofs.rs", |text| {
            let line = "use crate::win::user32::usage::Usage;\n";
            text.replacen(line, &line.repeat(2), 1)
        }),
        // 片方の枝だけが一つ足した use が、取り込みで両方残った証明のファイル。
        |repo| repo.edit("crates/sake/src/win/user32/proofs.rs", |text| format!("{text}\nuse super::{{Filter, Hwnd, frame::Insets, monitors}};\n")),
    ],
};

#[cfg(test)]
mod tests {
    use super::{Declared, attributes, declared, imported_names};

    #[test]
    fn declarations_and_their_attributes_are_read() {
        assert_eq!(declared("mod proofs;"), Some(Declared::Module("proofs")));
        assert_eq!(declared("use super::Usage;"), Some(Declared::Use("use super::Usage;")));
        assert_eq!(declared("    use super::Usage;"), None);
        assert_eq!(declared("use super::{"), None);
        assert_eq!(declared("mod tests { fn helper() {} }"), None);
        assert_eq!(attributes(&["fn a() {}", "#[cfg(kani)]", "mod proofs;"], 2), ["#[cfg(kani)]"]);
    }

    #[test]
    fn imported_names_are_the_leaves() {
        assert_eq!(imported_names("use super::{Filter, frame::{self, Insets}, keys as k, Trait as _, all::*};"), ["Filter", "frame", "Insets", "k"]);
        assert!(imported_names("mod proofs;").is_empty());
    }
}
