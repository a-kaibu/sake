//! 規則 `outside-locks`: ワークスペースの外の Cargo.lock (checks/*・fuzz) が、手元の crate の依存と一致する。
//!
//! ワークスペースの crate に依存を足して、ワークスペースの Cargo.lock だけを新しくすると、CI の
//! `cargo clippy --locked` が checks/*・fuzz で初めて失敗する。ここで手元の lint から分かるようにする。

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use crate::{Repo, Report, Rule};

/// ワークスペースの Cargo.lock (手元の crate の試験の依存も載り、`cargo` が毎回照合する)。
const ROOT_LOCK: &str = "Cargo.lock";
/// 自己試験に使う、ワークスペースの外の Cargo.lock。
const FUZZ_LOCK: &str = "fuzz/Cargo.lock";

/// Cargo.lock のうち読む欄。
#[derive(Deserialize)]
struct Lock {
    /// crate の一覧。
    #[serde(default)]
    package: Vec<Package>,
}

/// Cargo.lock の crate の一つ。
#[derive(Deserialize)]
struct Package {
    /// 名前。
    name: String,
    /// 取り寄せた元。手元の crate には無い。
    source: Option<String>,
    /// 依存 (名前、または名前と版)。
    #[serde(default)]
    dependencies: Vec<String>,
}

/// 依存の表。
type Dependencies = BTreeMap<String, Dependency>;

/// Cargo.toml のうち、ほかから使われる時に効く依存の欄。
#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Manifest {
    /// 依存。
    #[serde(default)]
    dependencies: Dependencies,
    /// ビルドの依存。
    #[serde(default)]
    build_dependencies: Dependencies,
    /// 目標ごとの依存。
    #[serde(default)]
    target: BTreeMap<String, Target>,
}

/// 目標ごとの依存の表。
#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Target {
    /// 依存。
    #[serde(default)]
    dependencies: Dependencies,
    /// ビルドの依存。
    #[serde(default)]
    build_dependencies: Dependencies,
}

/// 依存の指定。
#[derive(Deserialize)]
#[serde(untagged)]
enum Dependency {
    /// 表 (別名で使う時は `package` に本来の名前)。
    Table {
        /// 本来の名前。
        package: Option<String>,
        /// feature が選ぶ依存。
        #[serde(default)]
        optional: bool,
    },
    /// 版の文字列。
    Version(serde::de::IgnoredAny),
}

/// 依存の表の crate の本来の名前と、feature が選ぶ依存か。
fn names(table: &Dependencies) -> impl Iterator<Item = (&str, bool)> {
    table.iter().map(|(key, dependency)| match dependency {
        Dependency::Table { package: Some(package), optional } => (package.as_str(), *optional),
        Dependency::Table { package: None, optional } => (key.as_str(), *optional),
        Dependency::Version(_) => (key.as_str(), false),
    })
}

/// Cargo.toml の依存の全て (名前と、feature が選ぶ依存か)。
fn wanted(manifest: &Manifest) -> BTreeSet<(&str, bool)> {
    let targets = manifest.target.values().flat_map(|target| names(&target.dependencies).chain(names(&target.build_dependencies)));
    names(&manifest.dependencies).chain(names(&manifest.build_dependencies)).chain(targets).collect()
}

/// ワークスペースの外のどの Cargo.lock でも、手元の crate の依存の名前が crates/ の Cargo.toml と同じ (feature が選ぶ依存は、在っても無くてもよい)。
pub fn outside_locks(repo: &Repo, report: &mut Report) {
    let locks: Vec<&str> = repo.under("", "Cargo.lock").map(|(path, _)| path).filter(|path| *path != ROOT_LOCK).collect();
    if !locks.contains(&FUZZ_LOCK) {
        report.add(FUZZ_LOCK, 1, "fuzz の Cargo.lock が無い");
    }
    for path in locks {
        let Some(lock) = crate::doc::load::<Lock>(repo, path, report) else { continue };
        for package in lock.value.package.iter().filter(|package| package.source.is_none()) {
            let manifest_path = format!("crates/{}/Cargo.toml", package.name);
            if !repo.has(&manifest_path) {
                continue;
            }
            let Some(manifest) = crate::doc::load::<Manifest>(repo, &manifest_path, report) else { continue };
            let locked: BTreeSet<&str> = package.dependencies.iter().filter_map(|dependency| dependency.split(' ').next()).collect();
            let wanted = wanted(&manifest.value);
            let missing = wanted.iter().filter(|(name, optional)| !optional && !locked.contains(name)).map(|(name, _)| *name);
            let left = locked.iter().copied().filter(|name| !wanted.iter().any(|(wanted, _)| wanted == name));
            for name in missing.chain(left) {
                report.add(path, 1, format!("{} の依存 `{name}` が {manifest_path} と違う (そのディレクトリで `cargo metadata --format-version 1` を動かして Cargo.lock を新しくする)", package.name));
            }
        }
    }
}

/// 自己試験: ワークスペースの crate に依存を足して、fuzz の Cargo.lock を新しくしない。
fn new_dependency_not_locked(repo: &mut Repo) {
    repo.edit("crates/sake/Cargo.toml", |text| text.replacen("[dependencies]\n", "[dependencies]\nserde.workspace = true\n", 1));
}

/// 自己試験: 別名で足した依存が Cargo.lock に無い。
fn renamed_dependency_not_locked(repo: &mut Repo) {
    repo.edit("crates/sake/Cargo.toml", |text| text.replacen("[dependencies]\n", "[dependencies]\nlibm2 = { package = \"another-libm\", version = \"1\" }\n", 1));
}

/// 自己試験: feature が選ぶ依存を、いつも使う依存にする。
fn optional_dependency_always_used(repo: &mut Repo) {
    repo.edit("crates/sake/Cargo.toml", |text| text.replacen("linkme = { workspace = true, optional = true }\n", "linkme.workspace = true\n", 1));
}

/// 自己試験: 本体とビルドの両方から外した依存が fuzz の Cargo.lock に残る。
fn removed_dependency_locked(repo: &mut Repo) {
    repo.edit("crates/sake/Cargo.toml", |text| text.replace("libm.workspace = true\n", ""));
}

/// 自己試験: fuzz の Cargo.lock を消す。
fn no_fuzz_lock(repo: &mut Repo) {
    repo.remove(FUZZ_LOCK);
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "outside-locks",
    kind: crate::Kind::Structure,
    about: "ワークスペースの外の Cargo.lock (checks/*・fuzz) に載る手元の crate の依存は、crates/ のその crate の Cargo.toml と同じ (依存を足した時に外の Cargo.lock も新しくする)",
    check: outside_locks,
    breaks: &[new_dependency_not_locked, renamed_dependency_not_locked, optional_dependency_always_used, removed_dependency_locked, no_fuzz_lock],
};
