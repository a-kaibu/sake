//! 変えたゲストと、それを Windows の実機と sake の実ホストで確かめるかの選び方。

use std::collections::{BTreeMap, BTreeSet};

use crate::change::Change;
use crate::pick::{Choice, spread};
use crate::repo::{Repo, ends, including};

/// ゲストの一覧。
const LIST: &str = "guest/guests.toml";
/// 実機の一つのゲストは一秒もかからず、作り直しも要らないので、試験より多めに選ぶ。
const NATIVE_SAMPLE: usize = 32;
/// 実機で一つに 7〜18 秒かかるゲスト。変えたときと毎朝だけ動かし、標本には選ばない。
pub const SLOW: [&str; 5] = ["dlgspy", "filetimes", "loaddx", "loadpairs", "strfold5"];
/// 変えたら、全てのゲストの作り方が変わりうるもの。
pub(crate) const TOOLS: [&str; 2] = ["crates/sake-guestbuild/", "crates/sake-testkit/build.rs"];
/// 実機の環境を作るもの。
const MACHINE: [&str; 2] = [".github/actions/windows-machine/", "crates/sake-guestbuild/src/fonts.rs"];

/// 実機の照合の組分け。
pub mod windows;

/// 一覧の行。
type Rows = BTreeMap<String, toml::Value>;

/// 一覧の、名前 -> 行。
fn rows(text: &str) -> Result<Rows, String> {
    let list: toml::Table = text.parse().map_err(|error| format!("{LIST}: {error}"))?;
    Ok(list.get("guest").and_then(toml::Value::as_array).into_iter().flatten().filter_map(|row| Some((row.get("name")?.as_str()?.to_owned(), row.clone()))).collect())
}

/// 変えたゲスト。
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Changed {
    /// 源・記録・一覧の行を変えたもの。
    pub own: BTreeSet<String>,
    /// 取り込むヘッダを変えたもの。
    pub through: BTreeSet<String>,
}

/// 変えたゲストの名前。
///
/// # Errors
///
/// 一覧を読めない。
pub fn changed(change: &Change, repo: &Repo) -> Result<Changed, String> {
    let known = rows(repo.text(LIST))?;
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
    let through = including(&sources, &headers).into_iter().filter_map(|path| path.strip_prefix("guest/")?.split('.').next()).filter(|name| known.contains_key(*name)).map(str::to_owned).collect();
    own.retain(|name| known.contains_key(name));
    Ok(Changed { own, through })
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
    let everywhere = change.touches(&TOOLS) || change.touches(&MACHINE);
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
    fn windows_runs_the_changed_guests_and_the_host_only_when_it_changed() {
        for (path, native, hosted) in [
            ("guest/beta.c", Some("beta"), Some("")),
            ("guest/loaddx.c", Some("loaddx"), Some("")),
            ("crates/sake/src/lib.rs", Some(""), Some("")),
            ("crates/sake-host-native/src/lib.rs", Some(""), Some("alpha beta loaddx")),
            // 時間のかかるゲストは標本に入れない。
            (".github/actions/windows-machine/action.yml", Some("alpha beta"), Some("")),
            ("crates/sake-guestbuild/src/lib.rs", Some("alpha beta"), Some("")),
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
}
