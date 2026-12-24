//! ファイルとコマンドを扱う小さい部品。

use std::fs;
use std::path::Path;
use std::process::Command;

pub use sake_guestbuild::tool::at;

pub fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(at(path))
}

pub fn write(path: &Path, text: &str) -> Result<(), String> {
    fs::write(path, text).map_err(at(path))
}

/// `command` を動かし、成功を確かめて標準出力を返す。
pub fn run(command: &mut Command) -> Result<Vec<u8>, String> {
    let name = command.get_program().to_string_lossy().into_owned();
    let output = command.stderr(std::process::Stdio::inherit()).output().map_err(|error| format!("{name} を起こせない: {error}"))?;
    if output.status.success() { Ok(output.stdout) } else { Err(format!("{name} が失敗した ({})", output.status)) }
}

/// 空の `dir` を作る (あれば中身ごと消してから)。
pub fn fresh(dir: &Path) -> Result<(), String> {
    remove(dir)?;
    fs::create_dir_all(dir).map_err(at(dir))
}

/// `dir` があれば中身ごと消す。
pub fn remove(dir: &Path) -> Result<(), String> {
    if dir.exists() { fs::remove_dir_all(dir).map_err(at(dir)) } else { Ok(()) }
}

/// `dir` の下の全ての道筋 (`dir` も含み、中身を親より先に)。
pub fn walk(dir: &Path) -> Result<Vec<std::path::PathBuf>, String> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).map_err(at(dir))? {
        let path = entry.map_err(at(dir))?.path();
        if path.is_dir() { found.extend(walk(&path)?) } else { found.push(path) }
    }
    found.push(dir.to_owned());
    Ok(found)
}

/// CI の実行のまとめに `text` を足す (CI でなければ何もしない)。
pub fn summarize(text: &str) -> Result<(), String> {
    use std::io::Write as _;
    let Some(path) = std::env::var_os("GITHUB_STEP_SUMMARY") else { return Ok(()) };
    let path = Path::new(&path);
    fs::OpenOptions::new().append(true).create(true).open(path).and_then(|mut file| file.write_all(text.as_bytes())).map_err(at(path))
}
