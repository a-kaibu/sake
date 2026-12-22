//! 規則 `os-free-files`: crates/sake-files は OS の番号を知らない。
//!
//! ファイルの層は Linux と Mac で共有する。開き方の旗・失敗の番号・`fcntl` の命令は OS ごとに違うので、OS の層が
//! 型 (`Access`・`Status`・`Refusal` など) に直してから渡す。番号や番号の名前がここに入ると、片方の OS の答えがもう片方に混ざる。

use crate::{Repo, Report, Rule};

/// crate の置き場。
const SOURCE: &str = "crates/sake-files/src/";

/// OS の番号の名前の頭 (`O_CREAT`・`F_DUPFD`・`S_IFREG`・`SEEK_SET`・`AT_FDCWD`・`SYS_open`)。
const PREFIXES: [&str; 6] = ["O_", "F_", "S_", "SEEK_", "AT_", "SYS_"];

/// OS の番号の名前か、旗の書き方である 16 進の数か。
fn is_number(word: &str) -> bool {
    let error = word.len() > 3 && word.starts_with('E') && word.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
    error || word.eq_ignore_ascii_case("errno") || word.starts_with("0x") || PREFIXES.iter().any(|prefix| word.starts_with(prefix))
}

/// 規則の検査。
fn free(repo: &Repo, report: &mut Report) {
    let mut seen = false;
    for (path, text) in repo.under(SOURCE, ".rs") {
        seen = true;
        for (at, line) in text.lines().enumerate().filter(|(_, line)| !line.trim_start().starts_with("//")) {
            for word in line.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').filter(|word| is_number(word)) {
                report.add(path, at.saturating_add(1), format!("{word}: ファイルの層に OS の番号を入れない (OS の層で型に直して渡す)"));
            }
        }
    }
    if !seen {
        report.add(SOURCE, 1, "crates/sake-files が無い (規則の相手が動いたら、規則も直す)");
    }
}

/// 規則 os-free-files と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "os-free-files",
    kind: crate::Kind::Structure,
    about: "crates/sake-files (Linux と Mac で共有するファイルの層) に、OS の旗・失敗・命令の番号や名前を書かない",
    check: free,
    breaks: &[
        |repo| repo.append("crates/sake-files/src/open.rs", "const O_CREAT: u32 = 512;"),
        |repo| repo.append("crates/sake-files/src/open.rs", "const CREATE: u32 = 0x200;"),
        |repo| repo.append("crates/sake-files/src/lib.rs", "const ENOENT: u8 = 2;"),
        |repo| repo.append("crates/sake-files/src/path.rs", "fn errno() -> u8 { 2 }"),
    ],
};
