//! 今のソースのうち、検査を選ぶのに読むもの。

use std::collections::{BTreeMap, BTreeSet};

/// 道 `path` の拡張子が `kinds` のどれかか。
pub(crate) fn ends(path: &str, kinds: &[&str]) -> bool {
    std::path::Path::new(path).extension().is_some_and(|kind| kinds.iter().any(|wanted| kind == *wanted))
}

/// 追跡しているファイルの道の全てと、[`Repo::wanted`] のものの中身。
#[derive(Debug, Default)]
pub struct Repo {
    /// 道 -> 中身。読まないものは `None`。
    pub files: BTreeMap<String, Option<String>>,
}

/// 一つの crate の作るもの。
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Targets {
    /// ライブラリを持つか。
    pub library: bool,
    /// 実行ファイルの名前。
    pub programs: BTreeSet<String>,
    /// 結合試験の名前。
    pub tests: BTreeSet<String>,
}

/// 何も言わない契約の行をまだ消していない crate の名前を、一行に一つ書く表。
pub(crate) const PENDING: &str = "docs/filler-pending.txt";

impl Repo {
    /// 中身を読むファイルか: 試験・証明・ゲストのソースと、crate の宣言、決まり文句を消していない crate の表。
    #[must_use]
    pub fn wanted(path: &str) -> bool {
        path.starts_with("crates/") && (path.ends_with("/Cargo.toml") || path.ends_with("/proofs.rs") || ends(path, &["rs"]) && path.contains("/tests/")) || path.starts_with("guest/") && ends(path, &["c", "h", "rc", "toml"]) || path == PENDING
    }

    /// 頭が `start`、終わりが `end` のファイルの、道と中身。
    pub fn under<'a>(&'a self, start: &'a str, end: &'a str) -> impl Iterator<Item = (&'a str, &'a str)> {
        self.files.range(start.to_owned()..).map(|(path, text)| (path.as_str(), text.as_deref())).take_while(move |(path, _)| path.starts_with(start)).filter(move |(path, _)| path.ends_with(end)).filter_map(|(path, text)| Some((path, text?)))
    }

    /// 読んだファイルの中身 (無いか、読まないものなら空)。
    #[must_use]
    pub fn text(&self, path: &str) -> &str {
        self.files.get(path).and_then(Option::as_deref).unwrap_or("")
    }

    /// crate `package` の宣言。
    ///
    /// # Errors
    ///
    /// Cargo.toml を読めない。
    pub fn manifest(&self, package: &str) -> Result<toml::Table, String> {
        let path = format!("crates/{package}/Cargo.toml");
        self.text(&path).parse().map_err(|error| format!("{path}: {error}"))
    }

    /// crate `package` の作るもの。
    ///
    /// # Errors
    ///
    /// Cargo.toml を読めない。
    pub fn targets(&self, package: &str) -> Result<Targets, String> {
        let manifest = self.manifest(package)?;
        let named = |kind: &str| manifest.get(kind).and_then(toml::Value::as_array).into_iter().flatten().filter_map(|row| Some(row.get("name")?.as_str()?.to_owned())).collect::<BTreeSet<_>>();
        let folder = format!("crates/{package}/");
        let mut found = Targets { library: false, programs: named("bin"), tests: named("test") };
        for path in self.files.range(folder.clone()..).map(|(path, _)| path.as_str()).take_while(|path| path.starts_with(&folder)) {
            match path[folder.len()..].split('/').collect::<Vec<_>>()[..] {
                ["src", "lib.rs"] => found.library = true,
                ["src", "main.rs"] if !manifest.contains_key("bin") => {
                    found.programs.insert(package.to_owned());
                }
                ["src", "bin", file] => found.programs.extend(file.strip_suffix(".rs").map(str::to_owned)),
                ["tests", file] => found.tests.extend(file.strip_suffix(".rs").map(str::to_owned)),
                ["tests", name, "main.rs"] => {
                    found.tests.insert(name.to_owned());
                }
                _ => {}
            }
        }
        Ok(found)
    }
}

/// `from` に書いた `#include "to"` の指すファイル。
pub(crate) fn resolved(from: &str, to: &str) -> String {
    let mut parts: Vec<&str> = from.split('/').collect();
    parts.pop();
    for part in to.split('/') {
        match part {
            ".." => {
                parts.pop();
            }
            "." => {}
            _ => parts.push(part),
        }
    }
    parts.join("/")
}

/// C のソース `sources` (道と中身) のうち、`changed` のどれかを、間接にでも取り込むもの。`changed` にあるソースも入る。
#[must_use]
pub fn including<'a>(sources: &[(&'a str, &str)], changed: &BTreeSet<String>) -> BTreeSet<&'a str> {
    let uses: Vec<(&str, BTreeSet<String>)> = sources
        .iter()
        .map(|(path, text)| {
            let names = text.lines().filter_map(|line| line.trim_start().strip_prefix('#')?.trim_start().strip_prefix("include")?.trim_start().strip_prefix('"')?.split_once('"'));
            (*path, names.map(|(name, _)| resolved(path, name)).collect())
        })
        .collect();
    let mut found: BTreeSet<&str> = uses.iter().map(|(path, _)| *path).filter(|path| changed.contains(*path)).collect();
    loop {
        let more: Vec<&str> = uses.iter().filter(|(path, used)| !found.contains(path) && used.iter().any(|name| changed.contains(name) || found.contains(name.as_str()))).map(|(path, _)| *path).collect();
        if more.is_empty() {
            return found;
        }
        found.extend(more);
    }
}

/// 道と中身からリポジトリを作る。
#[cfg(test)]
pub(crate) fn repo(files: &[(&str, &str)]) -> Repo {
    Repo { files: files.iter().map(|(path, text)| ((*path).to_owned(), Repo::wanted(path).then(|| (*text).to_owned()))).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_targets_of_a_crate_are_read_from_its_files_and_manifest() {
        let found = repo(&[
            ("crates/a/Cargo.toml", "[[test]]\nname = \"slow\"\npath = \"x.rs\"\n"),
            ("crates/a/src/lib.rs", ""),
            ("crates/a/src/main.rs", ""),
            ("crates/a/src/bin/more.rs", ""),
            ("crates/a/tests/one.rs", ""),
            ("crates/a/tests/two/main.rs", ""),
            ("crates/a/tests/common/help.rs", ""),
            ("crates/ab/Cargo.toml", "[[bin]]\nname = \"b\"\n"),
            ("crates/ab/src/main.rs", ""),
        ]);
        let set = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect::<BTreeSet<_>>();
        assert_eq!(found.targets("a"), Ok(Targets { library: true, programs: set(&["a", "more"]), tests: set(&["one", "slow", "two"]) }));
        assert_eq!(found.targets("ab"), Ok(Targets { library: false, programs: set(&["b"]), tests: set(&[]) }));
    }

    #[test]
    fn a_header_reaches_the_sources_that_include_it_through_others() {
        let sources = [("guest/a.c", "#include \"user.h\"\n"), ("guest/b.c", "#include <out.h>\n"), ("guest/user.h", "#  include \"out.h\"\n"), ("guest/crt/proofs/p.c", "#include \"../../out.h\"\n")];
        let changed = |path: &str| BTreeSet::from([path.to_owned()]);
        assert_eq!(including(&sources, &changed("guest/out.h")), BTreeSet::from(["guest/a.c", "guest/user.h", "guest/crt/proofs/p.c"]));
        assert_eq!(including(&sources, &changed("guest/b.c")), BTreeSet::from(["guest/b.c"]));
    }
}
