//! crate の依存と、配る wasm に入る crate。

use super::globals::touches;
use super::{ARCHITECTURE, Component, components, sources};
use crate::doc;
use crate::{Repo, Report};

/// 並び `entries` (行と名前) で、前より名前の順で早いもの。
fn misplaced(entries: &[(usize, String)]) -> impl Iterator<Item = &(usize, String)> {
    entries.windows(2).filter_map(|pair| match pair {
        [before, after] if after.1 < before.1 => Some(after),
        _ => None,
    })
}

/// crate を足すたびに一行を足す表は、名前の順。末尾に足すと、並行する PR が同じ所でぶつかる。
fn ordered(repo: &Repo, components: &[Component], report: &mut Report) {
    let tables: Vec<(usize, String)> = components.iter().map(|component| (component.line, component.name.clone())).collect();
    let shared: Vec<(usize, String)> = crate::manifest::entries(repo.text("Cargo.toml"), "workspace.dependencies").into_iter().filter(|(_, name)| name == "sake" || name.starts_with("sake-")).collect();
    for (path, entries) in [(ARCHITECTURE, tables), ("Cargo.toml", shared)] {
        for (line, name) in misplaced(&entries) {
            report.add(path, *line, format!("{name} は名前の順の所に書く (末尾に足すと、並行する PR がぶつかる)"));
        }
    }
}

/// 依存は表に書いたものだけ。どの crate も表にあり、表の component は全て実在する。
pub(crate) fn dependencies(repo: &Repo, report: &mut Report) {
    let components = components(repo, report);
    ordered(repo, &components, report);
    for (path, text) in repo.under("crates/", "/Cargo.toml") {
        let Some(name) = path.strip_prefix("crates/").and_then(|rest| rest.strip_suffix("/Cargo.toml")) else { continue };
        if name.contains('/') {
            continue;
        }
        let Some(component) = components.iter().find(|component| component.name == name) else {
            report.add(path, 1, format!("architecture.toml に [component.{name}] が無い"));
            continue;
        };
        // 特定の環境だけの依存 ([target.'cfg(...)'.dependencies]) も同じ表で照合する。
        // `[target.'cfg(...)'.dependencies.NAME]` の形の表も、その環境の依存の表として数える。
        let mut targets: Vec<&str> = Vec::new();
        for header in text.lines().filter_map(|line| line.trim().strip_prefix('[').and_then(|rest| rest.strip_suffix(']'))).filter(|header| header.starts_with("target.")) {
            let section = [".build-dependencies", ".dependencies"].iter().find_map(|kind| header.rfind(&format!("{kind}.")).or_else(|| header.ends_with(kind).then(|| header.len().saturating_sub(kind.len()))).and_then(|at| header.get(..at.saturating_add(kind.len()))));
            if let Some(section) = section
                && !targets.contains(&section)
            {
                targets.push(section);
            }
        }
        let sections: Vec<&str> = ["dependencies", "build-dependencies"].into_iter().chain(targets).collect();
        for section in sections {
            for (line, dep) in crate::manifest::entries(text, section) {
                let optional = component.optional.contains(&dep) && text.lines().nth(line.saturating_sub(1)).is_some_and(|entry| entry.contains("optional = true"));
                if !component.dependencies.contains(&dep) && !optional {
                    report.add(path, line, format!("[{section}] の `{dep}`: {name} ({}) に architecture.toml が許す依存は {:?} だけ", component.about, component.dependencies));
                } else if !component.test_only && !optional && components.iter().any(|other| other.name == dep && other.test_only) {
                    report.add(path, line, format!("[{section}] の `{dep}`: test_only の crate は、test_only でない {name} の製品の依存にできない ([dev-dependencies] に書く)"));
                }
            }
        }
    }
    for component in components.iter().filter(|component| !component.executable) {
        let root = component.root();
        for (path, _) in repo.under(&root, ".rs") {
            let inner = path.strip_prefix(&root).unwrap_or(path);
            if inner == "src/main.rs" || inner.starts_with("src/bin/") {
                report.add(path, 1, format!("{}: executable = true でない crate の実行ファイル。使う人へのコマンドは `sake` のサブコマンドにする (crates/sake-cli/src/main.rs が振り分ける)", component.name));
            }
        }
        let manifest = format!("{root}Cargo.toml");
        for (at, line) in repo.text(&manifest).lines().enumerate() {
            if line.trim() == "[[bin]]" {
                report.add(&manifest, at.saturating_add(1), format!("{}: executable = true でない crate の [[bin]]", component.name));
            }
        }
    }
    for component in &components {
        if !repo.has(&format!("{}Cargo.toml", component.root())) {
            report.add(ARCHITECTURE, component.line, format!("{}: crates/{}/Cargo.toml が無い", component.name, component.name));
        }
    }
}

/// 配る wasm を作る crate。
const SHIPPED_ROOT: &str = "sake-node";

/// 標準の B 木。型ごとに本体が複製されて wasm が MB の単位で大きくなる。
const STD_BTREE: [&str; 8] = [
    "std::collections::BTreeMap",
    "std::collections::BTreeSet",
    "std::collections::btree_map",
    "std::collections::btree_set",
    "alloc::collections::BTreeMap",
    "alloc::collections::BTreeSet",
    "alloc::collections::btree_map",
    "alloc::collections::btree_set",
];

/// `[dependencies]` と、環境ごとの `[target.*.dependencies]` の名前 (build・試験だけの依存と、feature が選ぶ依存は配る物に入らない)。
pub(crate) fn normal_dependencies(repo: &Repo, component: &Component, report: &mut Report) -> Vec<String> {
    let Some(manifest) = doc::load::<toml::Table>(repo, &format!("{}Cargo.toml", component.root()), report) else { return Vec::new() };
    let targets = manifest.value.get("target").and_then(toml::Value::as_table).into_iter().flat_map(|targets| targets.values());
    let tables = manifest.value.get("dependencies").into_iter().chain(targets.filter_map(|target| target.get("dependencies")));
    let entries = tables.filter_map(toml::Value::as_table).flatten();
    entries.filter(|(_, spec)| spec.get("optional").and_then(toml::Value::as_bool) != Some(true)).map(|(name, _)| name.clone()).collect()
}

/// 全ての種類の依存 (試験と build の分も) の名前。
fn any_dependencies(repo: &Repo, component: &Component, report: &mut Report) -> Vec<String> {
    let Some(manifest) = doc::load::<toml::Table>(repo, &format!("{}Cargo.toml", component.root()), report) else { return Vec::new() };
    let targets = manifest.value.get("target").and_then(toml::Value::as_table).into_iter().flat_map(|targets| targets.values()).filter_map(toml::Value::as_table);
    let holders = core::iter::once(&manifest.value).chain(targets);
    holders.flat_map(|holder| ["dependencies", "dev-dependencies", "build-dependencies"].map(|kind| holder.get(kind))).flatten().filter_map(toml::Value::as_table).flat_map(|table| table.keys().cloned()).collect()
}

/// 配る wasm に入る component (sake-node と、そこから辿れる依存) と、どこからもまだ使われていない製品の部品。
///
/// 実行ファイルを持たず誰も頼らない crate は、いずれ製品につながる部品なので、つなぐ前から同じ決まりで見る。
pub(crate) fn shipped(repo: &Repo, report: &mut Report) -> Vec<Component> {
    let components = components(repo, report);
    let used: Vec<String> = components.iter().flat_map(|component| any_dependencies(repo, component, report)).collect();
    let waiting = components.iter().filter(|component| {
        let has = |file: &str| repo.under(&format!("{}{file}", component.root()), ".rs").next().is_some();
        has("src/lib.rs") && !has("src/main.rs") && !has("src/bin/") && !used.contains(&component.name)
    });
    let mut names: Vec<String> = core::iter::once(SHIPPED_ROOT.to_owned()).chain(waiting.map(|component| component.name.clone()).filter(|name| name != SHIPPED_ROOT)).collect();
    let mut out = Vec::new();
    while let Some(name) = names.get(out.len()).cloned() {
        let component = components.iter().find(|component| component.name == name);
        for dependency in component.into_iter().flat_map(|component| normal_dependencies(repo, component, report)) {
            if !names.contains(&dependency) {
                names.push(dependency);
            }
        }
        out.push(component);
    }
    out.into_iter().flatten().cloned().collect()
}

/// 配る wasm に入る crate は、標準の `BTreeMap`・`BTreeSet` でなく `sake_ordered` を使う。
pub(crate) fn shipped_btree(repo: &Repo, report: &mut Report) {
    for component in shipped(repo, report) {
        for (relative, path) in sources(repo, &component) {
            if relative == "build.rs" {
                continue;
            }
            for (line, found) in touches(repo, path, &STD_BTREE, &[], &[], false, report) {
                report.add(path, line, format!("`{found}`: {} は配る wasm に入る。sake_ordered の同じ名前の型を使う", component.name));
            }
        }
    }
}

/// crate の中の相対パス `relative` (src/ の下) のモジュールの道筋 (`src/imports.rs` は `crate::imports`)。
/// crate の根 (lib.rs・main.rs) と src/ の外は `None`。
pub(super) fn module_path(relative: &str) -> Option<String> {
    let inner = relative.strip_prefix("src/")?.strip_suffix(".rs")?;
    let inner = inner.strip_suffix("/mod").unwrap_or(inner);
    (inner != "lib" && inner != "main").then(|| format!("crate::{}", inner.replace('/', "::")))
}
