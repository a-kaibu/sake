//! git から変更とソースを読む。

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

use sake_ci::change::{Change, File, hunks};
use sake_ci::flux::{self, Checked};
use sake_ci::flux_shared::{shared, uses};
use sake_ci::pick::Choice;
use sake_ci::repo::Repo;
use sake_guestbuild::tool::{at, output};

/// git の答え。
fn git(args: &[&str]) -> Result<String, String> {
    output(Command::new("git").args(["-c", "core.quotePath=false"]).args(args)).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// 標準入力 `input` を渡した git の答え。
fn answered(args: &[&str], input: String) -> Result<Vec<u8>, String> {
    let failed = |error| format!("git {}: {error}", args.join(" "));
    let mut child = Command::new("git").args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().map_err(failed)?;
    let mut stdin = child.stdin.take().ok_or_else(|| "git の標準入力が無い".to_owned())?;
    // 答えを読む間に書かないと、両側のパイプが詰まる。
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    let done = child.wait_with_output().map_err(failed)?;
    writer.join().map_err(|_| "git へ書くスレッドが止まった".to_owned())?.map_err(failed)?;
    if done.status.success() { Ok(done.stdout) } else { Err(format!("git {} が失敗した", args.join(" "))) }
}

/// 追跡しているファイルの道。
fn paths() -> Result<Vec<String>, String> {
    Ok(git(&["ls-files", "-z"])?.split('\0').filter(|path| !path.is_empty()).map(str::to_owned).collect())
}

/// 作業木のファイルの文 (無ければ `None`)。
fn text(path: &str) -> Result<Option<String>, String> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(at(Path::new(path))(error)),
    }
}

/// 今のソース。
pub fn repo() -> Result<Repo, String> {
    let read = |path: String| {
        let found = if Repo::wanted(&path) { text(&path)? } else { None };
        Ok((path, found))
    };
    Ok(Repo { files: paths()?.into_iter().map(read).collect::<Result<_, String>>()? })
}

/// 変更 `change` が変えた公開の定数と篩型の関数を使う、他の crate のソース。
pub fn users(change: &Change, repo: &Repo) -> Result<Vec<String>, String> {
    let shared = shared(change);
    let mut found = Vec::new();
    if shared.is_empty() {
        return Ok(found);
    }
    for path in repo.files.keys().filter(|path| path.starts_with("crates/") && path.contains("/src/")) {
        if text(path)?.is_some_and(|text| uses(path, &text, &shared)) {
            found.push(path.clone());
        }
    }
    Ok(found)
}

/// 変更 `change` が触れた crate のソース (道 -> 中身)。
pub fn sources(change: &Change, repo: &Repo) -> Result<BTreeMap<String, String>, String> {
    let folders: BTreeSet<String> = change.paths().filter_map(|path| Some(format!("crates/{}/src/", path.strip_prefix("crates/")?.split('/').next()?))).collect();
    let mut found = BTreeMap::new();
    for path in repo.files.keys().filter(|path| std::path::Path::new(path).extension().is_some_and(|kind| kind == "rs") && !path.ends_with("/proofs.rs") && folders.iter().any(|folder| path.starts_with(folder.as_str()))) {
        if let Some(text) = text(path)? {
            found.insert(path.clone(), text);
        }
    }
    Ok(found)
}

/// `base` からの変更で Flux が検査するもの。
pub fn refined(base: &str, repo: &Repo) -> Result<Choice<Checked>, String> {
    let change = change(base)?;
    flux::select(&change, repo, &users(&change, repo)?)
}

/// `git cat-file --batch` の答えから、頼んだ `count` 個の中身を順に読む。無かったものは `None`。
fn contents(mut answer: &[u8], count: usize) -> Option<Vec<Option<String>>> {
    let mut found = Vec::new();
    for _ in 0..count {
        let (head, rest) = answer.split_at_checked(answer.iter().position(|byte| *byte == b'\n')?)?;
        let head = std::str::from_utf8(head).ok()?;
        answer = rest.get(1..)?;
        if head.ends_with(" missing") {
            found.push(None);
            continue;
        }
        let size: usize = head.rsplit(' ').next()?.parse().ok()?;
        let (text, rest) = answer.split_at_checked(size)?;
        found.push(Some(String::from_utf8_lossy(text).into_owned()));
        answer = rest.get(1..)?;
    }
    Some(found)
}

/// `base` との分かれ目から、今のコミットまでの変更。
pub fn change(base: &str) -> Result<Change, String> {
    let from = git(&["merge-base", base, "HEAD"])?.trim().to_owned();
    let diff = |more: &[&str]| git(&[&["diff", "--no-renames", "--no-color", "--no-prefix"], more, &[from.as_str(), "HEAD"]].concat());
    let names: Vec<String> = diff(&["--name-only", "-z"])?.split('\0').filter(|name| !name.is_empty()).map(str::to_owned).collect();
    let shown = diff(&["-U0"])?;
    let mut lines: BTreeMap<&str, _> = hunks(&shown).into_iter().collect();
    let asked: Vec<String> = names.iter().map(|name| format!("{from}:{name}")).collect();
    let before = contents(&answered(&["cat-file", "--batch"], asked.join("\n"))?, names.len()).ok_or_else(|| "git cat-file の答えを読めない".to_owned())?;
    let files = names.iter().zip(before).map(|(path, old)| Ok(File { path: path.clone(), old, new: text(path)?, hunks: lines.remove(path.as_str()).unwrap_or_default() })).collect::<Result<_, String>>()?;
    Ok(Change { files })
}

/// 追跡しているファイルの、取り出したままの中身のハッシュ。index のものとは、.gitattributes の改行の設定などで違うことがある: コンパイラは
/// `include_str!` などで取り出したままのバイトを読む。
pub fn hashes() -> Result<BTreeMap<String, String>, String> {
    let paths = paths()?;
    let answer = answered(&["hash-object", "--no-filters", "--stdin-paths"], paths.join("\n"))?;
    let hashes: Vec<String> = String::from_utf8_lossy(&answer).lines().map(str::to_owned).collect();
    if hashes.len() == paths.len() { Ok(paths.into_iter().zip(hashes).collect()) } else { Err("git hash-object の答えが足りない".to_owned()) }
}
