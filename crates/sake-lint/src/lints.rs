//! どの crate も同じ lint を使い、その場で黙らせない。

use std::collections::BTreeMap;

use serde::Deserialize;
use toml::Value;

use crate::{Repo, Report, arch, doc, syntax};

/// 道具 (rustc・clippy) から、lint の名前と強さの表。継ぐ表は `workspace = true` だけを持つ。
type Lints = BTreeMap<String, Value>;

/// マニフェストのうち、lint の表。
#[derive(Default, Deserialize)]
struct Manifest {
    #[serde(default)]
    lints: Lints,
    #[serde(default)]
    workspace: Workspace,
}

/// ワークスペースの lint の表。
#[derive(Default, Deserialize)]
struct Workspace {
    #[serde(default)]
    lints: Lints,
}

/// ワークスペースの外 (checks/・fuzz/) でも誤りにする clippy の組。
const GROUPS: [&str; 3] = ["all", "pedantic", "nursery"];

/// lint の強さ (`"deny"` か `{ level = "deny", .. }`)。
fn level(value: &Value) -> Option<&str> {
    value.as_str().or_else(|| value.get("level")?.as_str())
}

/// ワークスペースの表がただ一つの基準。crate はそれを継ぐ。cargo は表の一部だけを変えて継げないので、一部を外す crate は
/// 写しを持ち、外した lint を architecture.toml の `omits` (unsafe_code は `unsafe = true`) に書く。写しは、外したもの以外の禁止を
/// 全て持ち、基準に無い許しを持たない。
pub(crate) fn required(repo: &Repo, report: &mut Report) {
    let Some(root) = doc::load::<Manifest>(repo, "Cargo.toml", report) else { return };
    let base = root.value.workspace.lints;
    for component in arch::components(repo, report) {
        let path = format!("{}Cargo.toml", component.root());
        let Some(manifest) = doc::load::<Manifest>(repo, &path, report) else { continue };
        let own = manifest.value.lints;
        let omitted = |lint: &str| component.omits.iter().any(|omit| omit == lint) || (lint == "unsafe_code" && component.unsafe_allowed);
        if own.contains_key("workspace") {
            if let Some(omit) = component.omits.first() {
                report.add(arch::ARCHITECTURE, component.line, format!("{}: ワークスペースの表を継いでいるので `{omit}` は外れていない (omits から消す)", component.name));
            }
            continue;
        }
        for (tool, lints) in base.iter().filter_map(|(tool, lints)| Some((tool, lints.as_table()?))) {
            let copy = own.get(tool).and_then(Value::as_table);
            for (lint, value) in lints.iter().filter(|(_, value)| level(value) != Some("allow")) {
                match (copy.and_then(|copy| copy.get(lint)), omitted(lint)) {
                    (None, true) => {}
                    (Some(found), false) if found == value => {}
                    (_, false) => report.add(&path, 1, format!("lint の表に `{lint}` の禁止がワークスペースの表のとおりに無い。`[lints] workspace = true` で継ぐか、architecture.toml の omits に理由を書く")),
                    (Some(_), true) => report.add(&path, 1, format!("`{lint}` は表にあるのに architecture.toml が外している")),
                }
            }
            let extra = copy.into_iter().flatten().filter(|(lint, value)| level(value) == Some("allow") && lints.get(lint.as_str()) != Some(value));
            for (lint, _) in extra {
                report.add(&path, 1, format!("`{lint}` の許しはワークスペースの表に無い"));
            }
        }
    }
    for path in ["checks/", "fuzz/"].into_iter().flat_map(|root| repo.under(root, "Cargo.toml")).map(|(path, _)| path) {
        let Some(manifest) = doc::load::<Manifest>(repo, path, report) else { continue };
        for group in GROUPS {
            if manifest.value.lints.get("clippy").and_then(|lints| level(lints.get(group)?)) != Some("deny") {
                report.add(path, 1, format!("ワークスペースの外の lint の表が `{group}` を誤りにしていない"));
            }
        }
    }
}

/// lint をその場で黙らせる属性が無い。字句へ分けるのは重いので、属性の名前の綴りのあるファイルだけを分ける。
pub(crate) fn no_local_allow(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.rust().filter(|(_, text)| text.contains("allow") || text.contains("expect")) {
        let mut lines = Vec::new();
        if let Some(stream) = syntax::tokens(path, text, report) {
            syntax::silencing_attributes(stream, &mut lines);
        }
        for line in lines {
            report.add(path, line, "lint をその場で黙らせない (cfg_attr の中も)。コードを直す");
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::tests::found;

    /// 基準の表と、crate `a` の表 `lints`、構成表に足す `omits`。
    fn with(lints: &str, omits: &str) -> Vec<String> {
        let root = "[workspace.lints.rust]\nunsafe_code = \"forbid\"\n[workspace.lints.clippy]\nall = { level = \"deny\", priority = -1 }\npanic = \"deny\"\nuse_self = \"allow\"\n";
        let table = format!("[component.a]\nabout = \"a\"\nunsafe = false\ndependencies = []\nhost_io = []\nio_paths = []\nreal_time = []\nthread_locals = []\nprocess_globals = []\n{omits}");
        found("required-lints", &[("Cargo.toml", root), ("architecture.toml", &table), ("crates/a/Cargo.toml", lints)])
    }

    #[test]
    fn a_crate_inherits_the_table_or_writes_what_it_leaves_out() {
        let rust = "[lints.rust]\nunsafe_code = \"forbid\"\n[lints.clippy]\nall = { level = \"deny\", priority = -1 }\n";
        assert_eq!(with("[lints]\nworkspace = true\n", ""), [""; 0]);
        assert_eq!(with("[lints]\nworkspace = true\n", "omits = [\"panic\"]\n"), ["architecture.toml:1"]);
        assert_eq!(with("[package]\n", "").len(), 3);
        assert_eq!(with(rust, ""), ["crates/a/Cargo.toml:1"]);
        assert_eq!(with(rust, "omits = [\"panic\"]\n"), [""; 0]);
        assert_eq!(with(&format!("{rust}panic = \"deny\"\n"), "omits = [\"panic\"]\n"), ["crates/a/Cargo.toml:1"]);
        assert_eq!(with(&format!("{rust}panic = \"deny\"\nfloat_cmp = \"allow\"\n"), ""), ["crates/a/Cargo.toml:1"]);
    }

    #[test]
    fn a_crate_outside_the_workspace_denies_the_same_groups() {
        let lints = "[lints.clippy]\nall = \"deny\"\npedantic = { level = \"deny\", priority = -1 }\nnursery = \"allow\"\n";
        assert_eq!(found("required-lints", &[("architecture.toml", "component = {}"), ("checks/x/Cargo.toml", lints)]), ["checks/x/Cargo.toml:1"]);
    }

    #[test]
    fn silencing_attributes_are_found_in_conditions_and_macros_but_not_in_text() {
        let text = concat!("// #[", "allow(x)]\nconst A: &str = \"#[", "allow(x)]\";\n#[cfg_attr(test, derive(Debug), ", "allow(x))]\nstruct B;\nmacro_rules! m { () => { #[cfg_attr(all(a, b), ", "expect(x))] fn f() {} }; }\n");
        assert_eq!(found("no-local-allow", &[("crates/a/src/lib.rs", text)]), ["crates/a/src/lib.rs:3", "crates/a/src/lib.rs:5"]);
    }
}
