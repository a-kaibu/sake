//! 開発の道具のコマンドに共通の部分。

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

/// 道筋 `path` を扱えなかった誤りの説明。
pub fn at(path: &Path) -> impl Fn(std::io::Error) -> String + '_ {
    move |error| format!("{}: {error}", path.display())
}

/// 道具 `name` を、引数を `answer` に渡して動かす。確かめたことが成り立てば 0、成り立たなければ 1、確かめられなければ理由を書いて 2 で終わる。
pub fn main(name: &str, answer: impl FnOnce(&[&str]) -> Result<bool, String>) -> ExitCode {
    let args: Result<Vec<String>, _> = std::env::args_os().skip(1).map(std::ffi::OsString::into_string).collect();
    let answered = args.map_err(|_| "引数が UTF-8 でない".to_owned()).and_then(|args| answer(&args.iter().map(String::as_str).collect::<Vec<_>>()));
    match answered {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(why) => {
            eprintln!("{name}: {why}");
            ExitCode::from(2)
        }
    }
}

/// `path` の文。
///
/// # Errors
///
/// 読めないか、UTF-8 でない。
pub fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(at(path))
}

/// `path` に `text` を書く。
///
/// # Errors
///
/// 書けない。
pub fn write(path: &Path, text: &str) -> Result<(), String> {
    fs::write(path, text).map_err(at(path))
}

/// `command` を動かし、成功を確かめて標準出力を返す。
///
/// # Errors
///
/// 起こせないか、成功しなかった。
pub fn output(command: &mut Command) -> Result<Vec<u8>, String> {
    let name = command.get_program().to_string_lossy().into_owned();
    let output = command.stderr(Stdio::inherit()).output().map_err(|error| format!("{name} を起こせない: {error}"))?;
    if output.status.success() { Ok(output.stdout) } else { Err(format!("{name} が失敗した ({})", output.status)) }
}

/// ゲストを作る `built` を用意し、動かすディレクトリ `runs` を消す。CI は target/ を次の run へ引き継ぐので、前の run のゲストが作った
/// ファイルが残り、「もうある」で実機の記録と違っていた。
///
/// # Errors
///
/// 消せないか、作れない。
pub fn places(built: &Path, runs: &[&Path]) -> Result<(), String> {
    runs.iter().try_for_each(|dir| remove(dir))?;
    fs::create_dir_all(built).map_err(at(built))
}

/// 空の `dir` を作る (あれば中身ごと消してから)。
///
/// # Errors
///
/// 消せないか、作れない。
pub fn fresh(dir: &Path) -> Result<(), String> {
    remove(dir)?;
    fs::create_dir_all(dir).map_err(at(dir))
}

/// `dir` があれば中身ごと消す。
///
/// # Errors
///
/// 消せない。
pub fn remove(dir: &Path) -> Result<(), String> {
    if dir.exists() { fs::remove_dir_all(dir).map_err(at(dir)) } else { Ok(()) }
}

/// `dir` の下の全ての道筋 (`dir` も含み、中身を親より先に)。
///
/// # Errors
///
/// 読めない。
pub fn walk(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).map_err(at(dir))? {
        let path = entry.map_err(at(dir))?.path();
        if path.is_dir() { found.extend(walk(&path)?) } else { found.push(path) }
    }
    found.push(dir.to_owned());
    Ok(found)
}

/// CI の指す、環境変数 `variable` のファイル (`GITHUB_STEP_SUMMARY`・`GITHUB_OUTPUT`・`GITHUB_ENV`) に `text` を足す (CI でなければ何もしない)。
///
/// # Errors
///
/// 書けない。
pub fn tell(variable: &str, text: &str) -> Result<(), String> {
    let Some(path) = std::env::var_os(variable) else { return Ok(()) };
    let path = Path::new(&path);
    fs::OpenOptions::new().append(true).create(true).open(path).and_then(|mut file| file.write_all(text.as_bytes())).map_err(at(path))
}

/// このリポジトリに入れない、版を固定した外の git の置き場。
pub struct Pinned {
    /// 取り寄せる URL。
    pub url: &'static str,
    /// コミット。
    pub revision: &'static str,
    /// 取り出す道筋 (sparse-checkout の書き方。`/*` なら全て)。
    pub paths: &'static str,
}

impl Pinned {
    /// `dir` に取り出す。同じ版があれば何もしない。
    ///
    /// # Errors
    ///
    /// 取り寄せられない。
    pub fn fetch(&self, dir: &Path) -> Result<(), String> {
        let git = |args: &[&str]| output(Command::new("git").arg("-C").arg(dir).args(["-c", "gc.auto=0"]).args(args));
        if dir.join(".git").is_dir() && git(&["rev-parse", "HEAD"]).is_ok_and(|head| head.trim_ascii() == self.revision.as_bytes()) {
            return Ok(());
        }
        fresh(dir)?;
        git(&["init", "-q"])?;
        git(&["sparse-checkout", "set", "--no-cone", self.paths])?;
        git(&["fetch", "-q", "--depth", "1", "--filter=blob:none", self.url, self.revision])?;
        // 取り寄せていない中身を、checkout が同じ URL から取り寄せる。
        git(&["remote", "add", "origin", self.url])?;
        git(&["config", "remote.origin.promisor", "true"])?;
        git(&["checkout", "-q", "FETCH_HEAD"]).map(drop)
    }
}

/// `place` の中身が `about` から作ったものでなければ、空にして `make` で作り、`about` を印に残す。
///
/// # Errors
///
/// `make` の失敗か、印を書けない。
pub fn made(place: &Path, about: &str, make: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
    let stamp = place.join("stamp");
    if stamp.is_file() && read(&stamp)? == about {
        return Ok(());
    }
    fresh(place)?;
    make()?;
    write(&stamp, about)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_an_earlier_run_left_is_gone() -> Result<(), String> {
        let root = std::env::temp_dir().join(format!("sake-places-{}", std::process::id()));
        let (built, run) = (root.join("built"), root.join("run"));
        fs::create_dir_all(run.join("hl")).map_err(at(&run))?;
        write(&run.join("hl/a"), "left")?;
        places(&built, &[&run])?;
        assert!(built.is_dir() && !run.exists());
        remove(&root)
    }
}
