//! 実機のゲストを動かす短命の子。親は一覧全体を照合してから実行ファイルを置いている。
//! 既定の起動なら名前だけで実行できる。各ゲストの子で全員分のファイルを調べ直さない。

use std::fs::{self, File};
use std::path::Path;
use std::process::{Command, Stdio};
use super::{FIRST_PLACE, Guest, PLACE, SOURCES, at, code_file, guests, placed, run};

fn simple(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

/// 別名や引数、標準入力のあるゲストは、従来どおり子も一覧から読み出す。
/// 起こし手の一行 (CreateProcessA) に Unicode のファイル名や複数行の入力を載せない。
pub(super) fn mode(guest: &Guest) -> &'static str {
    if simple(&guest.name) && guest.file.is_none() && guest.arguments.is_empty() && guest.stdin.is_none() {
        "prepared"
    } else {
        "guest"
    }
}

/// 親が置いた二つのディレクトリで、名前に道筋や拡張子を含まない場合だけ使う。
pub(super) fn prepared(dir: &str, name: &str) -> Result<bool, String> {
    if !matches!(dir, PLACE | FIRST_PLACE) || !simple(name) {
        return Err(format!("用意した実行ファイルの場所か名前が違う: {dir} {name}"));
    }
    native(dir, name, &format!("{name}.exe"), &[], None)
}

/// 単独の `guest` は親の照合を経ないので、毎回一覧から探す。
pub(super) fn guest(dir: &str, name: &str) -> Result<bool, String> {
    let guests = guests::read(Path::new(SOURCES))?;
    let guest = guests.iter().find(|guest| guest.name == name).ok_or_else(|| format!("{SOURCES}/guests.toml にゲスト {name} が無い"))?;
    native(dir, name, &guest.file_name(), &guest.arguments, guest.stdin.as_deref())
}

/// 標準入力の記録 (guest/nuldevice.golden の null.write など) は、読み書きできる NUL で取った。
/// `Stdio::null()` は読むだけの NUL を渡し、書くと ERROR_ACCESS_DENIED になるので、自分で開く。
fn native(dir: &str, name: &str, file: &str, arguments: &[String], text: Option<&str>) -> Result<bool, String> {
    let exe = placed(Path::new(dir), file)?;
    let mut command = Command::new(&exe);
    if let Some(dir) = exe.parent() {
        command.current_dir(dir);
    }
    command.args(arguments);
    let stdin = if text.is_some() { Stdio::piped() } else { File::options().read(true).write(true).open("NUL").map_err(at(Path::new("NUL")))?.into() };
    let code = run(command, stdin, text, &format!("windows-{name}"))?;
    let file = code_file(name);
    fs::write(&file, code.map_or_else(String::new, |code| code.to_string())).map_err(at(&file))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_default_launches_can_use_the_prepared_file() {
        let mut guest: Guest = toml::from_str("name = 'demo_1-x'\nabout = 'test'").unwrap();
        assert_eq!(mode(&guest), "prepared");
        assert_eq!(guest.file_name(), "demo_1-x.exe");
        guest.file = Some("é.exe".into());
        assert_eq!(mode(&guest), "guest");
        guest.file = None;
        guest.arguments.push("two words".into());
        assert_eq!(mode(&guest), "guest");
        guest.arguments.clear();
        guest.stdin = Some(String::new());
        assert_eq!(mode(&guest), "guest");
    }

    #[test]
    fn prepared_rejects_other_directories_and_paths() {
        for name in ["", "a.exe", "../a", r"..\a", "a:b", "a b", "a\nb"] {
            assert!(prepared(PLACE, name).is_err());
            assert!(prepared(FIRST_PLACE, name).is_err());
        }
        assert!(prepared("target", "a").is_err());
    }
}
