//! 篩型の検査 (Flux) の、変更で検査する crate と検査器の旗。

use std::collections::BTreeSet;

use crate::change::{Change, File};
use crate::pick::Choice;
use crate::repo::{Repo, ends};

/// 検査するもの。
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Checked {
    /// 検査する crate。
    pub packages: Vec<String>,
    /// 検査器の旗。
    pub flags: String,
}

/// 旗を渡す環境変数に置けるバイト数。Linux は一つの環境変数を 128 KiB (`MAX_ARG_STRLEN`) までしか渡せない。
const FLAG_BYTES: usize = 120 * 1024;

/// `packages` を検査する Flux の cargo の並列の数。`None` は cargo の既定。
///
/// sake-windows は全ての DLL に依存する。その検査を並べると大きな検査器がいくつも同時に動き (合わせて 14 GB 超、一つの最大は約 10 GB)、
/// CI の 16 GB の機械が応答しなくなるので、一つずつ検査する。Flux は依存の crate も検査器で作るので、sake-windows に依存する crate
/// (sake-cli など) を選んでも同じ (PR 3734 は sake-windows を選ばずに 2 回、実行機ごと落ちた)。
#[must_use]
pub fn jobs(packages: &[String], repo: &Repo) -> Option<&'static str> {
    let mut seen = BTreeSet::new();
    let mut left: Vec<String> = packages.to_vec();
    while let Some(name) = left.pop() {
        if name == "sake-windows" {
            return Some("1");
        }
        if seen.insert(name.clone()) {
            left.extend(dependencies(repo, &name));
        }
    }
    None
}

/// crate `package` のビルドが依存する名前 (OS ごとの表も。外の crate の名前も混じる)。読めなければ空。
fn dependencies(repo: &Repo, package: &str) -> Vec<String> {
    let Ok(manifest) = repo.manifest(package) else { return Vec::new() };
    let targets = manifest.get("target").and_then(toml::Value::as_table).into_iter().flat_map(|targets| targets.values().filter_map(toml::Value::as_table));
    std::iter::once(&manifest).chain(targets).filter_map(|table| table.get("dependencies")?.as_table()).flat_map(|table| table.keys().cloned()).collect()
}

/// crate `package` を Flux で検査するか。
fn enabled(repo: &Repo, package: &str) -> Result<bool, String> {
    let manifest = repo.manifest(package)?;
    let setting = ["package", "metadata", "flux", "enabled"].iter().try_fold(&toml::Value::Table(manifest), |value, key| value.get(key)).and_then(toml::Value::as_bool);
    Ok(setting == Some(true))
}

/// Flux で検査する全ての crate。
///
/// # Errors
///
/// Cargo.toml を読めない。
pub fn packages(repo: &Repo) -> Result<Vec<String>, String> {
    let all = repo.under("crates/", "/Cargo.toml").filter_map(|(path, _)| path.strip_prefix("crates/")?.strip_suffix("/Cargo.toml")).filter(|name| !name.contains('/'));
    all.filter_map(|name| enabled(repo, name).map(|on| on.then(|| name.to_owned())).transpose()).collect()
}

/// `path` を含む、crates の下の一番広いディレクトリで、`above` に無いもの。無ければ `path`。
fn widest(path: &str, above: &BTreeSet<&str>) -> String {
    let folder = path.match_indices('/').map(|(at, _)| &path[..at]).find(|folder| *folder != "crates" && !above.contains(folder));
    folder.map_or_else(|| path.to_owned(), |folder| format!("{folder}/**"))
}

/// コメントの行と空行のほかは変わらないか。Flux は属性と本体を読むので、コメントだけの変更は検査の答えを変えない。
fn comments_only(file: &File) -> bool {
    let read = |text: &Option<String>| text.as_deref().map(|text| text.lines().filter(|line| !line.trim().is_empty() && !line.trim_start().starts_with("//")).map(str::to_owned).collect::<Vec<_>>());
    file.old.is_some() && read(&file.old) == read(&file.new)
}

/// 変更 `change` で検査するもの。
///
/// 変えたソースのある crate の src を全て検査する。変えた型や篩型を使う、変えていない関数も検査するためで、
/// 変えたファイルだけを検査すると、型を移した PR が緑のまま main で検査器が落ちる (PR 1963 と `retrieve.rs`)。他の crate は、変えた公開の
/// 定数と篩型の関数を使うファイル `users` ([`crate::flux_shared::uses`]) だけを検査し、残りは毎朝の run が検査する。
///
/// # Errors
///
/// Cargo.toml を読めない。
pub fn select(change: &Change, repo: &Repo, users: &[String]) -> Result<Choice<Checked>, String> {
    let revision = |text: &Option<String>| text.iter().flat_map(|text| text.lines()).find(|line| line.starts_with("flux-rs = ")).map(str::to_owned);
    if change.touches(&["rust-toolchain.toml", ".github/actions/flux/"]) || change.file("Cargo.toml").is_some_and(|file| revision(&file.old) != revision(&file.new)) {
        return Ok(Choice::All);
    }
    let source = |path: &&str| path.starts_with("crates/") && ends(path, &["rs"]) && !path.ends_with("/proofs.rs") && ["/src/", "/build/", "/build.rs"].iter().any(|part| path.contains(part));
    let files: Vec<&str> = change.files.iter().filter(|file| file.new.is_some() && !comments_only(file)).map(|file| file.path.as_str()).filter(source).collect();
    let folders: BTreeSet<&str> = files.iter().filter_map(|path| path.split('/').nth(1)).collect();
    let changed = folders.into_iter().filter_map(|name| enabled(repo, name).map(|on| on.then(|| name.to_owned())).transpose()).collect::<Result<Vec<_>, _>>()?;
    let mut packages: BTreeSet<String> = changed.iter().cloned().collect();
    let mut files = files;
    for user in users.iter().map(String::as_str).filter(source) {
        let Some(name) = user.split('/').nth(1) else { continue };
        if enabled(repo, name)? {
            packages.insert(name.to_owned());
            files.push(user);
        }
    }
    if packages.is_empty() {
        return Ok(Choice::Some(Checked::default()));
    }
    // -Finclude から外れた項目は、その crate の中では篩型を信じるが、他の crate から使うと「検査に含めなかった項目」の誤りになる。変えていない
    // ソースは全て -Finclude-trusted に置き、中身を検査せずに篩型だけを使えるようにする。両方に当たる項目は検査されないので、二つは重ねない。
    //
    // build.rs の作った表は、-Finclude-trusted に置いても検査するので (sake の表だけで 75〜130 秒)、作るソースを変えたときだけ -Finclude に
    // 置き、他はどちらにも置かない (全ての表は毎朝の run が検査する)。表の項目を他の crate の変えたソースが使えば、誤りになる。
    let whole: Vec<String> = changed.iter().map(|name| format!("crates/{name}/src/")).collect();
    let checked = |path: &str| files.contains(&path) || whole.iter().any(|folder| path.starts_with(folder.as_str()));
    let above: BTreeSet<&str> = repo.files.keys().map(String::as_str).chain(files.iter().copied()).filter(|path| checked(path)).flat_map(|path| path.match_indices('/').map(|(at, _)| &path[..at])).collect();
    let sources = repo.files.keys().filter(|path| path.starts_with("crates/") && ends(path, &["rs"]) && !checked(path));
    let trusted: BTreeSet<String> = sources.map(|path| widest(path, &above)).collect();
    let tables = files.iter().any(|path| !path.contains("/src/")).then_some("target/**/*.rs");
    let outside = files.iter().copied().filter(|path| !whole.iter().any(|folder| path.starts_with(folder.as_str())));
    let included = whole.iter().map(|folder| format!("{folder}**")).chain(outside.chain(tables).map(str::to_owned));
    let flags = included.map(|path| format!("-Finclude=glob:{path}")).chain(trusted.into_iter().map(|path| format!("-Finclude-trusted=glob:{path}"))).collect::<Vec<_>>().join(" ");
    Ok(if flags.len() > FLAG_BYTES { Choice::All } else { Choice::Some(Checked { packages: packages.into_iter().collect(), flags }) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::change::edit;
    use crate::repo::repo;

    const ON: &str = "[package.metadata.flux]\nenabled = true\n";

    fn sources() -> Repo {
        let empty = ["crates/a/build.rs", "crates/a/src/lib.rs", "crates/a/src/win/menu.rs", "crates/a/src/win/deep/more.rs", "crates/a/tests/x.rs", "crates/b/src/lib.rs", "crates/c/src/lib.rs"];
        repo(&empty.map(|path| (path, "")).into_iter().chain([("crates/a/Cargo.toml", ON), ("crates/b/Cargo.toml", ""), ("crates/c/Cargo.toml", ON)]).collect::<Vec<_>>())
    }

    fn picked(paths: &[&str]) -> Choice<Checked> {
        select(&Change { files: paths.iter().map(|path| edit(path, Some("a"), Some("b"))).collect() }, &sources(), &[]).unwrap_or(Choice::All)
    }

    #[test]
    fn the_crates_of_the_changed_sources_are_checked_whole_and_the_rest_is_trusted() {
        // 変えていない lib.rs と deep/more.rs も、変えた型を使いうるので検査する。
        let trusted = ["crates/a/build.rs", "crates/a/tests/**", "crates/b/**", "crates/c/**"].map(|path| format!("-Finclude-trusted=glob:{path}"));
        let flags = format!("-Finclude=glob:crates/a/src/** {}", trusted.join(" "));
        assert_eq!(picked(&["crates/a/src/win/menu.rs", "README.md"]), Choice::Some(Checked { packages: vec!["a".to_owned()], flags }));
        let Choice::Some(checked) = picked(&["crates/a/build.rs"]) else { panic!("全てを選んだ") };
        assert!(checked.flags.starts_with("-Finclude=glob:crates/a/src/** -Finclude=glob:crates/a/build.rs -Finclude=glob:target/**/*.rs -Finclude-trusted="), "{}", checked.flags);
    }

    #[test]
    fn a_user_of_a_changed_item_is_checked_alone() {
        let change = Change { files: vec![edit("crates/b/src/lib.rs", Some("a"), Some("b"))] };
        let Ok(Choice::Some(checked)) = select(&change, &sources(), &["crates/a/src/win/menu.rs".to_owned()]) else { panic!("選べない") };
        assert_eq!(checked.packages, ["a"]);
        assert!(checked.flags.contains("-Finclude=glob:crates/a/src/win/menu.rs -Finclude-trusted="), "{}", checked.flags);
    }

    #[test]
    fn a_check_reaching_every_dll_runs_one_at_a_time() {
        let repo = repo(&[
            ("crates/sake-user32/Cargo.toml", "[dependencies]\nsake-core.workspace = true\n"),
            ("crates/sake-drive/Cargo.toml", "[dependencies]\nsake-windows.workspace = true\n"),
            ("crates/sake-cli/Cargo.toml", "[target.'cfg(unix)'.dependencies]\nsake-drive.workspace = true\n"),
            ("crates/sake-core/Cargo.toml", "[dev-dependencies]\nsake-windows.workspace = true\n"),
        ]);
        let named = |names: &[&str]| jobs(&names.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>(), &repo);
        assert_eq!(named(&["sake-user32", "sake-windows"]), Some("1"));
        assert_eq!(named(&["sake-cli"]), Some("1"), "依存の先の sake-windows");
        assert_eq!(named(&["sake-user32"]), None, "試験だけの依存は検査に作らない");
    }

    #[test]
    fn a_change_of_comments_alone_checks_nothing() {
        let change = |new: &str| Change { files: vec![edit("crates/a/src/lib.rs", Some("/// a\nfn f() {}\n"), Some(new))] };
        assert_eq!(select(&change("fn f() {}\n\n// b\n"), &sources(), &[]).ok(), Some(Choice::Some(Checked::default())));
        assert_ne!(select(&change("#[flux_rs::trusted]\nfn f() {}\n"), &sources(), &[]).ok(), Some(Choice::Some(Checked::default())));
    }

    #[test]
    fn crates_without_refinements_are_not_checked() {
        for path in ["crates/b/src/lib.rs", "crates/a/tests/x.rs", "crates/a/src/proofs.rs", "README.md"] {
            assert_eq!(picked(&[path]), Choice::Some(Checked::default()), "{path}");
        }
        assert_eq!(packages(&sources()), Ok(vec!["a".to_owned(), "c".to_owned()]));
    }

    #[test]
    fn another_checker_checks_everything() {
        assert_eq!(picked(&["rust-toolchain.toml"]), Choice::All);
        let pinned = |line: &str| select(&Change { files: vec![edit("Cargo.toml", Some("flux-rs = 1\n"), Some(line))] }, &sources(), &[]);
        assert_eq!(pinned("flux-rs = 2\n"), Ok(Choice::All));
        assert_eq!(pinned("flux-rs = 1\nmore = 2\n"), Ok(Choice::Some(Checked::default())));
    }
}
