//! `ShellExecute` の動詞・名前の形・表示の指定と、子のコマンド行 (guest/shellrun.golden、guest/runas.golden)。
//!
//! Windows 実機で測った規則:
//! - 動詞は NULL か `open` (大文字小文字を区別しない)。`ShellExecuteEx` の `runas` は管理者に上げる。
//! - 名前は引用符で囲めて、拡張子が無ければ `.exe` を足す。
//! - 子のコマンド行は引用符つきの完全な名前、空白一つ、引数 (引数が無くても空でも空白は残る)。

use std::fmt::Write as _;

use sake_num::{Absent, OrAbsent as _};

/// 受ける拡張子。
const EXE: &str = ".exe";

/// 読み分けた動詞。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verb {
    /// 既定の動作 (NULL と `open`。管理者に上げない)。
    Default,
    /// `runas` (管理者に上げる)。
    RunAs,
}

/// 名前の探し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// `X:\` から書いた名前。
    Full,
    /// 区切りのある相対の名前 (作業のディレクトリから読む)。
    Relative,
    /// 区切りの無い名前 (作業のディレクトリ、システムのディレクトリ、`PATH` の順に探す)。
    Bare,
}

/// 起こすものの名前。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    /// 引用符を外し、拡張子が無ければ `.exe` を足した名前。
    pub name: Vec<u16>,
    /// 拡張子を足す前の、拡張子の無い名前。
    pub extensionless: Option<Vec<u16>>,
    /// 探し方。
    pub reach: Reach,
    /// 拡張子が `.exe` か。
    pub executable: bool,
}

const fn unit(byte: u8) -> u16 {
    u16::from_le_bytes([byte, 0])
}

/// 単位の列が、大文字小文字を区別せず ASCII の `word` か。
fn is_word(units: &[u16], word: &str) -> bool {
    units.len() == word.len() && units.iter().zip(word.bytes()).all(|(&found, byte)| u8::try_from(found).is_ok_and(|found| found.eq_ignore_ascii_case(&byte)))
}

/// 動詞の単位 (NULL なら `None`) を読み分ける。
///
/// # 契約
/// - 拒む: NULL でも `open` でも `runas` でもなければ `None`
/// - 後: NULL と `open` は [`Verb::Default`]、`runas` は [`Verb::RunAs`]
#[must_use]
pub fn verb_of(verb: Option<&[u16]>) -> Option<Verb> {
    match verb {
        None => Some(Verb::Default),
        Some(text) if is_word(text, "open") => Some(Verb::Default),
        Some(text) if is_word(text, "runas") => Some(Verb::RunAs),
        Some(_) => None,
    }
}

/// 名前 `file` の形。
///
/// # 契約
/// - 拒む: 空の名前、途中の引用符、`/`・`*`・`?`、ドライブの後の他の `:` (URL と代替ストリーム)、`\` で始まる名前、
///   ドライブの後に `\` の無い名前、`\`・`.`・空白で終わる名前は `None` (どれも測っていない)
/// - 後: 引用符の組を外し、最後の部分に `.` が無ければ `.exe` を足した名前
#[must_use]
pub fn program_of(file: &[u16]) -> Option<Program> {
    let quote = unit(b'"');
    let text = file.strip_prefix(&[quote]).and_then(|inner| inner.strip_suffix(&[quote])).absent(Absent::NotFound, file);
    let slash = unit(b'\\');
    let refused = [quote, unit(b'/'), unit(b'*'), unit(b'?')];
    if text.iter().any(|found| refused.contains(found)) {
        return None;
    }
    let drive = text.get(1) == Some(&unit(b':'));
    let rest = if drive { text.get(2..)? } else { text };
    if rest.contains(&unit(b':')) || (drive != (rest.first() == Some(&slash))) {
        return None;
    }
    if text.last().is_none_or(|last| [slash, unit(b'.'), unit(b' ')].contains(last)) {
        return None;
    }
    let leaf = text.rsplit(|&found| found == slash).next()?;
    let reach = if drive {
        Reach::Full
    } else if leaf.len() == text.len() {
        Reach::Bare
    } else {
        Reach::Relative
    };
    if leaf.contains(&unit(b'.')) {
        let executable = leaf.len().checked_sub(EXE.len()).and_then(|start| leaf.get(start..)).is_some_and(|tail| is_word(tail, EXE));
        return Some(Program { name: text.to_vec(), extensionless: None, reach, executable });
    }
    let name = text.iter().copied().chain(EXE.encode_utf16()).collect();
    Some(Program { name, extensionless: Some(text.to_vec()), reach, executable: true })
}

/// 子の起動の情報へ渡すと測った表示の指定 (SW_HIDE・SW_SHOWNORMAL・SW_SHOWMAXIMIZED・SW_SHOWNOACTIVATE・SW_SHOWDEFAULT)。
#[must_use]
pub const fn shown(show: u32) -> Option<u16> {
    match show {
        0 => Some(0),
        1 => Some(1),
        3 => Some(3),
        4 => Some(4),
        10 => Some(10),
        _ => None,
    }
}

/// 子のコマンド行: 引用符つきの完全な名前 (`C:` と道筋の部分)、空白一つ、引数。
///
/// # 契約
/// - 後: `"C:\` + 部分を `\` でつないだもの + `" ` + `parameters`
#[must_use]
pub fn command_line(parts: &[&str], parameters: &[u16]) -> Vec<u16> {
    let mut path = String::from("\"C:");
    for part in parts {
        // String への書き込みは失敗しない。
        let _infallible = write!(path, "\\{part}");
    }
    path.push_str("\" ");
    path.encode_utf16().chain(parameters.iter().copied()).collect()
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
