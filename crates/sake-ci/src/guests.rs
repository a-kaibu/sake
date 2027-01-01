//! 変えたゲストと、それを Windows の実機と sake の実ホストで確かめるかの選び方。

use std::collections::{BTreeMap, BTreeSet};

use crate::change::Change;
use crate::pick::{Choice, spread};
use crate::repo::{Repo, ends, including, resolved};

/// ゲストの一覧。
const LIST: &str = "guest/guests.toml";
/// 実機の一つのゲストは一秒もかからず、作り直しも要らないので、試験より多めに選ぶ。
const NATIVE_SAMPLE: usize = 32;
/// 実機で一つに 7〜18 秒かかるゲスト。変えたときと毎朝だけ動かし、標本には選ばない。
pub const SLOW: [&str; 5] = ["dlgspy", "filetimes", "loaddx", "loadpairs", "strfold5"];
/// 変えたら、全てのゲストの作り方が変わりうるもの。
pub(crate) const TOOLS: [&str; 4] = [
    "crates/sake-guestbuild/", "crates/sake-testkit/build.rs",
    ".github/actions/llvm/action.yml", ".github/actions/llvm/install.rs",
];
/// [`TOOLS`] のうち、Linux と Mac のゲストしか作らないもの。Windows の実機との照合には響かない。
const OTHER_SYSTEMS: [&str; 3] = ["crates/sake-guestbuild/src/elf.rs", "crates/sake-guestbuild/src/linux.rs", "crates/sake-guestbuild/src/mac.rs"];
/// 実機の環境を作るもの。
const MACHINE: [&str; 2] = [".github/actions/windows-machine/", "crates/sake-guestbuild/src/fonts.rs"];

/// 実機の照合の組分け。
pub mod windows;

/// 一覧の行。
pub(crate) type Rows = BTreeMap<String, toml::Value>;

/// 一覧の、名前 -> 行。
fn rows(text: &str) -> Result<Rows, String> {
    let list: toml::Table = text.parse().map_err(|error| format!("{LIST}: {error}"))?;
    Ok(list.get("guest").and_then(toml::Value::as_array).into_iter().flatten().filter_map(|row| Some((row.get("name")?.as_str()?.to_owned(), row.clone()))).collect())
}

/// 現在の一覧の行を読む。照合の選び方は呼ぶ側が決める。
///
/// # Errors
///
/// 一覧を読めない。
pub(crate) fn listed(repo: &Repo) -> Result<Rows, String> {
    rows(repo.text(LIST))
}

/// .c と .rc は別のゲストにも取り込まれる。画像などの材料だけの変更も、それを読む .rc の変更と同じに扱う。
fn sources_changed<'a>(sources: &[(&'a str, &str)], change: &Change) -> BTreeSet<&'a str> {
    let files: BTreeSet<&str> = change.paths().filter(|path| path.starts_with("guest/")).collect();
    if files.is_empty() {
        return BTreeSet::new();
    }
    let mut direct: BTreeSet<String> = files.iter().filter(|path| ends(path, &["c", "rc"])).map(|path| (*path).to_owned()).collect();
    for &(path, text) in sources.iter().filter(|(path, _)| ends(path, &["rc"])) {
        if sake_guestbuild::resource_files(text).any(|name| files.contains(resolved(path, name).as_str())) {
            direct.insert(path.to_owned());
        }
    }
    including(sources, &direct)
}

/// 変えたゲスト。
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Changed {
    /// 源・埋め込む資源・記録・一覧の行を変えたもの。
    pub own: BTreeSet<String>,
    /// 取り込むヘッダを変えたもの。
    pub through: BTreeSet<String>,
    /// `own` のうち一覧で専用の照合を指定したゲストの名前と、使う試験の名前。
    pub tests: BTreeMap<String, String>,
}

/// 変えたゲストの名前。
///
/// # Errors
///
/// 一覧を読めない。
pub fn changed(change: &Change, repo: &Repo) -> Result<Changed, String> {
    changed_using_list(change, repo, &listed(repo)?)
}

/// 現在の一覧を共有する呼び出し側のための、変更したゲストの選び方。`known` は `listed(repo)` の行。
///
/// # Errors
///
/// 前の一覧を読めない。
pub(crate) fn changed_using_list(change: &Change, repo: &Repo, known: &Rows) -> Result<Changed, String> {
    let mut own = BTreeSet::new();
    let mut headers = BTreeSet::new();
    if let Some(list) = change.file(LIST) {
        let before = rows(list.old.as_deref().unwrap_or(""))?;
        own.extend(known.iter().filter(|(name, row)| before.get(*name) != Some(*row)).map(|(name, _)| name.clone()));
    }
    for path in change.paths() {
        if path.starts_with("guest/crt/") && !path.starts_with("guest/crt/proofs/") {
            headers.insert("guest/crt.h".to_owned());
        } else if ends(path, &["h"]) {
            headers.insert(path.to_owned());
        } else if let Some(file) = path.strip_prefix("guest/windows-2025/").or_else(|| path.strip_prefix("guest/")).filter(|file| !file.contains('/') && !ends(file, &["def"])) {
            own.extend(file.split('.').next().map(str::to_owned));
        }
    }
    let sources: Vec<(&str, &str)> = repo.under("guest/", "").filter(|(path, _)| path.matches('/').count() == 1).collect();
    own.extend(sources_changed(&sources, change).into_iter().filter_map(|path| path.strip_prefix("guest/")?.split('.').next()).map(str::to_owned));
    let through = including(&sources, &headers).into_iter().filter_map(|path| path.strip_prefix("guest/")?.split('.').next()).filter(|name| known.contains_key(*name)).map(str::to_owned).collect();
    own.retain(|name| known.contains_key(name));
    let tests = own.iter().filter_map(|name| {
        let row = known.get(name)?;
        if row.get("own")?.as_bool()? {
            Some((name.clone(), row.get("tests").and_then(toml::Value::as_str).unwrap_or(name).to_owned()))
        } else {
            None
        }
    }).collect();
    Ok(Changed { own, through, tests })
}

/// 変えたら、Windows で全てのゲストを動かすもの。ゲストの源を変えずに結果を変えるので、標本では気づけない。
const EVERY: [&str; 5] = [
    "rust-toolchain.toml",
    // 取り出したファイルのバイトを Windows でだけ変えうる。
    ".gitattributes",
    // 前の run の実行ファイルを使い回すかを決める。
    "crates/sake-ci/src/build.rs",
    "crates/sake-ci/src/times.rs",
    // 動かすゲストを選ぶ。
    "crates/sake-ci/src/guests.rs",
];

/// 記録と比べるゲストの、比べる所ごとの名前。
#[derive(Debug, PartialEq, Eq)]
pub struct Compared {
    /// Windows の実機。
    pub native: Choice<BTreeSet<String>>,
    /// Windows で動かす sake の実ホスト。
    pub hosted: Choice<BTreeSet<String>>,
}

/// 実機と実ホストで動かすゲスト。
///
/// # Errors
///
/// 一覧を読めない。
pub fn compared(change: &Change, repo: &Repo) -> Result<Compared, String> {
    if change.touches(&EVERY) {
        return Ok(Compared { native: Choice::All, hosted: Choice::All });
    }
    let changed = changed(change, repo)?;
    let golden: Vec<String> = rows(repo.text(LIST))?.into_iter().filter(|(_, row)| row.get("golden").and_then(toml::Value::as_bool) == Some(true)).map(|(name, _)| name).collect();
    let tool = |path: &str| TOOLS.iter().any(|tool| path.starts_with(tool)) && !OTHER_SYSTEMS.contains(&path);
    let everywhere = change.paths().any(tool) || change.touches(&MACHINE);
    let shared = golden.iter().filter(|name| !SLOW.contains(&name.as_str()) && (everywhere || changed.through.contains(*name))).cloned().collect();
    let native: BTreeSet<String> = golden.iter().filter(|name| changed.own.contains(*name)).cloned().chain(spread(shared, NATIVE_SAMPLE)).collect();
    // 実ホストを変えたときだけ。偽のホストとの照合は試験がするので、標本でよい。
    let hosted = if change.touches(&["crates/sake-host-native/"]) { native.iter().cloned().chain(spread(golden, NATIVE_SAMPLE)).collect() } else { BTreeSet::new() };
    let native = if change.touches(&["crates/sake-ci/src/guests/windows.rs"]) { Choice::All } else { Choice::Some(native) };
    Ok(Compared { native, hosted: Choice::Some(hosted) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::change::edit;
    use crate::repo::repo;

    const ROWS: &str = "[[guest]]\nname = \"alpha\"\ngolden = true\n\n[[guest]]\nname = \"beta\"\ngolden = true\n\n[[guest]]\nname = \"loaddx\"\ngolden = true\n";

    fn sources() -> Repo {
        repo(&[(LIST, ROWS), ("guest/alpha.c", "#include \"user.h\"\n"), ("guest/beta.c", "#include \"out.h\"\n"), ("guest/loaddx.c", ""), ("guest/user.h", "#include \"out.h\"\n"), ("guest/out.h", "")])
    }

    fn change(path: &str) -> Change {
        Change { files: vec![edit(path, Some("a\n"), Some("b\n"))] }
    }

    fn names(choice: &Choice<BTreeSet<String>>) -> Option<String> {
        match choice {
            Choice::All => None,
            Choice::Some(names) => Some(names.iter().cloned().collect::<Vec<_>>().join(" ")),
        }
    }

    #[test]
    fn a_guest_changes_by_its_own_files_its_row_and_the_headers_it_includes() {
        for (path, own, through) in [("guest/beta.golden", "beta", ""), ("guest/windows-2025/beta.diff", "beta", ""), ("guest/user.h", "", "alpha"), ("guest/out.h", "", "alpha beta"), ("guest/none.c", "", ""), ("guest/linux/alpha.c", "", "")] {
            let found = changed(&change(path), &sources()).unwrap_or_default();
            let join = |names: BTreeSet<String>| names.into_iter().collect::<Vec<_>>().join(" ");
            assert_eq!((join(found.own), join(found.through)), (own.to_owned(), through.to_owned()), "{path}");
        }
        let row = Change { files: vec![edit(LIST, Some(&ROWS.replace("alpha\"\ngolden = true", "alpha\"")), Some(ROWS))] };
        assert_eq!(changed(&row, &sources()).unwrap_or_default().own, BTreeSet::from(["alpha".to_owned()]));
    }

    #[test]
    fn a_shared_resource_changes_every_guest_that_embeds_it() {
        let repo = repo(&[
            (LIST, ROWS),
            ("guest/alpha.rc", "1 BITMAP \"images/four.bmp\"\n"),
            ("guest/beta.rc", "2 BITMAP \"images/four.bmp.bak\"\n"),
            ("guest/loaddx.rc", "#include \"alpha.rc\"\n"),
        ]);
        // 消した資源も名前だけで選ぶ。時間のかかるゲストもヘッダの標本にはしない。
        let removed = Change { files: vec![edit("guest/images/four.bmp", Some("a"), None)] };
        let found = compared(&removed, &repo).map(|compared| names(&compared.native));
        assert_eq!(found, Ok(Some("alpha loaddx".to_owned())));
        assert_eq!(compared(&change("guest/alpha.rc"), &repo).map(|compared| names(&compared.native)), found);
        assert_eq!(changed(&change("guest/other/four.bmp"), &repo), Ok(Changed::default()));
    }

    #[test]
    fn windows_runs_the_changed_guests_and_the_host_only_when_it_changed() {
        for (path, native, hosted) in [
            ("guest/beta.c", Some("beta"), Some("")),
            ("guest/loaddx.c", Some("loaddx"), Some("")),
            ("crates/sake/src/lib.rs", Some(""), Some("")),
            ("crates/sake-host-native/src/lib.rs", Some(""), Some("alpha beta loaddx")),
            // 時間のかかるゲストは標本に入れない。
            (".github/actions/windows-machine/action.yml", Some("alpha beta"), Some("")),
            ("crates/sake-guestbuild/src/lib.rs", Some("alpha beta"), Some("")),
            (".github/actions/llvm/install.rs", Some("alpha beta"), Some("")),
            ("crates/sake-guestbuild/src/mac.rs", Some(""), Some("")),
            ("crates/sake-guestbuild/src/linux.rs", Some(""), Some("")),
            ("rust-toolchain.toml", None, None),
            (".gitattributes", None, None),
            ("crates/sake-ci/src/times.rs", None, None),
            ("crates/sake-ci/src/guests.rs", None, None),
            ("crates/sake-ci/src/guests/windows.rs", None, Some("")),
        ] {
            let found = compared(&change(path), &sources()).map(|found| (names(&found.native), names(&found.hosted)));
            assert_eq!(found, Ok((native.map(str::to_owned), hosted.map(str::to_owned))), "{path}");
        }
    }

    /// 翻訳する試験だけの選択を変えても、ゲスト自身・ヘッダ・実ホスト・実機の選択規則による照合を変えない。
    #[test]
    fn translated_fixture_policy_does_not_change_native_selection() {
        let repo = sources();
        let paths = ["guest/beta.c", "guest/out.h", "guest/loaddx.c", "crates/sake-host-native/src/lib.rs", "crates/sake-ci/src/guests.rs", "crates/sake-ci/src/guests/windows.rs", ".gitattributes"];
        for mask in 0..(1usize << paths.len()) {
            let files = paths.iter().enumerate().filter(|(at, _)| mask & (1usize << at) != 0).flat_map(|(_, path)| change(path).files).collect();
            let baseline = Change { files };
            let expected = compared(&baseline, &repo);
            for policy in ["crates/sake-ci/src/suite/fixtures/translated.rs", "crates/sake-ci/src/suite/fixtures/translated/another.rs"] {
                let mut combined = baseline.clone();
                combined.files.extend(change(policy).files);
                assert_eq!(compared(&combined, &repo), expected, "{mask}: {policy}");
            }
        }
    }
}
