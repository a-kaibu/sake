//! どの `mod` からも宣言されていない `.rs`。コンパイラは読まないので、移し替えの後に残った古い写しは、直しても何も変わらないまま残る。
//! rustc にはこれを指す lint が無い。
//!
//! 各 package の根 (src/lib.rs・src/main.rs・src/bin と、Cargo.toml の `path`) から `mod` と文字列の `include!` を辿り、
//! src の下で辿り着かないファイルを指す。

use std::collections::BTreeSet;
use std::path::Path;

use quote::ToTokens as _;
use syn::ext::IdentExt as _;
use syn::{Item, LitStr};

use crate::{Repo, Report};

/// パス `dir` の下の `name`。`..` と `.` は畳む。
fn join(dir: &str, name: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in dir.split('/').chain(name.split('/')) {
        match part {
            "" | "." => {}
            ".." => drop(parts.pop()),
            part => parts.push(part),
        }
    }
    parts.join("/")
}

/// ファイル `path` のあるディレクトリ。
fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// 属性の `#[path = "..."]`。
fn path_attribute(attributes: &[syn::Attribute]) -> Option<String> {
    attributes.iter().filter(|attribute| attribute.path().is_ident("path")).find_map(|attribute| {
        let value = attribute.meta.require_name_value().ok()?;
        syn::parse2::<LitStr>(value.value.to_token_stream()).ok().map(|text| text.value())
    })
}

/// 他のファイルを読む宣言。
#[derive(Debug)]
pub(crate) enum Declared {
    /// `mod`。
    Module {
        name: String,
        /// `#[path = "..."]`。
        written: Option<String>,
        /// `mod x { ... }` の中。
        inner: Option<Vec<Declared>>,
    },
    /// 文字列の `include!`。
    Include(String),
}

/// `items` の中の宣言。
pub(crate) fn declared(items: &[Item]) -> Vec<Declared> {
    let of = |item: &Item| {
        if let Item::Mod(module) = item {
            let inner = module.content.as_ref().map(|(_, items)| declared(items));
            return Some(Declared::Module { name: module.ident.unraw().to_string(), written: path_attribute(&module.attrs), inner });
        }
        let Item::Macro(call) = item else { return None };
        let text = call.mac.path.is_ident("include").then(|| call.mac.parse_body::<LitStr>().ok())??;
        Some(Declared::Include(text.value()))
    };
    items.iter().filter_map(of).collect()
}

/// 辿っている途中の状態。
struct Walk<'a> {
    repo: &'a Repo,
    reached: BTreeSet<String>,
}

impl Walk<'_> {
    /// ファイル `path` を読み、その子の `mod` が `modules` の下にあるとして辿る。
    fn file(&mut self, path: &str, modules: &str) {
        if !self.repo.has(path) || !self.reached.insert(path.to_owned()) {
            return;
        }
        // 読めないファイルは、他の規則が指す。
        if let Some(facts) = self.repo.read(path) {
            self.declared(&facts.modules, (path, modules), false);
        }
    }

    /// `all` を辿る。`inline` は `mod x { ... }` の中か。
    fn declared(&mut self, all: &[Declared], (path, modules): (&str, &str), inline: bool) {
        for one in all {
            match one {
                Declared::Include(text) => self.file(&join(parent(path), text), modules),
                Declared::Module { name, written, inner } => {
                    let written = written.as_ref().map(|written| join(if inline { modules } else { parent(path) }, written));
                    match (inner, written) {
                        (Some(inner), written) => {
                            let below = written.unwrap_or_else(|| join(modules, name));
                            self.declared(inner, (path, &below), true);
                        }
                        (None, Some(file)) => self.file(&file, parent(&file)),
                        (None, None) => {
                            let below = join(modules, name);
                            self.file(&format!("{below}.rs"), &below);
                            self.file(&join(&below, "mod.rs"), &below);
                        }
                    }
                }
            }
        }
    }
}

/// package のディレクトリ `package` の根のファイル。
fn roots(repo: &Repo, package: &str) -> Vec<String> {
    let source = join(package, "src");
    let mut roots = vec![join(&source, "lib.rs"), join(&source, "main.rs")];
    let binaries = format!("{}/", join(&source, "bin"));
    for (path, _) in repo.under(&binaries, ".rs") {
        let below = path.strip_prefix(&binaries).unwrap_or(path);
        if !below.contains('/') || below.matches('/').count() == 1 && below.ends_with("/main.rs") {
            roots.push(path.to_owned());
        }
    }
    let manifest = repo.text(&join(package, "Cargo.toml"));
    for line in manifest.lines() {
        if let Some(written) = line.trim().strip_prefix("path").and_then(|rest| rest.trim_start().strip_prefix('=')) {
            let written = written.trim().trim_matches('"');
            if Path::new(written).extension().is_some_and(|extension| extension == "rs") {
                roots.push(join(package, written));
            }
        }
    }
    roots
}

/// src の下の、どの `mod` からも辿り着かない `.rs`。
pub(crate) fn orphan_sources(repo: &Repo, report: &mut Report) {
    let packages: Vec<&str> = repo
        .under("", "Cargo.toml")
        .filter(|(path, text)| path.ends_with("/Cargo.toml") && text.contains("[package]"))
        .map(|(path, _)| parent(path))
        .collect();
    let mut walk = Walk { repo, reached: BTreeSet::new() };
    for package in &packages {
        for root in roots(repo, package) {
            walk.file(&root, parent(&root));
        }
    }
    for package in packages {
        let source = format!("{}/", join(package, "src"));
        for (path, _) in repo.under(&source, ".rs") {
            if !walk.reached.contains(path) {
                report.add(path, 1, "どの mod からも宣言されていないので、コンパイルされない。消すか mod を足す");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::tests::found;

    #[test]
    fn a_file_without_a_mod_is_found() {
        let files = [
            ("crates/a/Cargo.toml", "[package]\nname = \"a\"\n[[bin]]\npath = \"src/tool.rs\"\n"),
            ("crates/a/src/lib.rs", "mod one;\npub mod group { mod two; }\n#[path = \"other/three.rs\"]\nmod three;\ninclude!(\"four.rs\");\n"),
            ("crates/a/src/one.rs", "#[cfg(test)]\nmod tests;\n"),
            ("crates/a/src/one/tests.rs", ""),
            ("crates/a/src/group/two/mod.rs", ""),
            ("crates/a/src/other/three.rs", ""),
            ("crates/a/src/four.rs", ""),
            ("crates/a/src/tool.rs", ""),
            ("crates/a/src/bin/run.rs", ""),
            ("crates/a/src/one/left.rs", ""),
            ("crates/a/src/two.rs", ""),
        ];
        assert_eq!(found("orphan-sources", &files), ["crates/a/src/one/left.rs:1", "crates/a/src/two.rs:1"]);
    }
}
