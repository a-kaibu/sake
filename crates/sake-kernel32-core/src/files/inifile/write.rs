//! 初期化ファイルへの書き込み。
//!
//! Windows 実機 (CI の Windows、guest/profwrite.golden) で測った規則:
//! - 答えは 1 で、最後のエラーは変えない。ファイルが無ければ作る (消すだけでも空のファイルができる)。三つとも NULL
//!   (書き出しの求め) はファイルに触れず、0 と ERROR_FILE_NOT_FOUND を返す。
//! - 書いたファイルは、どの行も CR LF で終わる (終わりの無かった最後の行にも付く)。
//! - 節と鍵の名前は前後の空白とタブを除き、ASCII の大文字と小文字を区別せず、重なれば最初の一つを扱う。値はそのまま書く。
//! - 鍵の値を替えると、`=` までと値の後の空白とタブは残り、`=` の後の空白と前の値が新しい値になる。
//! - 節の終わりは、次の節があれば、その前の最後の中身の行 (空行と `;` の行でない行) の後、無ければファイルの終わり。
//!   無い鍵は節の終わりに `鍵=値` を足し、無い節はファイルの終わりに `[節]` と足す。
//! - 値が NULL なら鍵の行だけを消し、鍵が NULL なら節の行から節の終わりまでを消す。無いものは消さない。

use sake_num::{Absent, OrAbsent as _};

use super::{Refusal, parse, same_name, trim};

/// 書く中身。
#[derive(Clone, Copy, Debug)]
pub struct Change<'a> {
    /// 節の名前 (前後の空白とタブを除いたもの)。
    pub section: &'a [u16],
    /// 鍵 (`None` なら節を消す)。
    pub key: Option<&'a [u16]>,
    /// 値 (`None` なら鍵を消す)。
    pub value: Option<&'a [u16]>,
}

/// `[` で始まる行か (節の行)。
fn header(line: &[u16]) -> bool {
    line.first() == Some(&0x5B)
}

/// 中身の行 (空行でも `;` の行でもない)。
fn content(line: &[u16]) -> bool {
    !matches!(trim(line).first(), None | Some(0x3B))
}

/// ファイルの中身 `text` (UTF-16) に `change` をした中身。
///
/// # 契約
/// - 拒む: [`parse`] の拒む中身と、[`same_name`] の拒む名前の組は `Unsupported` の種類
/// - 後: モジュールの説明の規則の中身 @test(profile_writes_follow_the_measured_rules) @test(sake::guests profwrite::the_default_host_matches_windows)
pub fn rewrite(text: &[u16], change: Change<'_>) -> Result<Vec<u16>, Refusal> {
    parse(text)?;
    // CR は行の終わりにしか無い (parse が他を拒んだ)。
    let mut lines = vec![Vec::new()];
    for &unit in text {
        match unit {
            0x0A => lines.push(Vec::new()),
            // CR は行の終わりにしか無い (parse が他を拒んだ)。
            0x0D => {}
            _ => {
                if let Some(line) = lines.last_mut() {
                    line.push(unit);
                }
            }
        }
    }
    if lines.last().is_some_and(Vec::is_empty) {
        lines.pop();
    }
    let mut start = None;
    for (at, line) in lines.iter().enumerate() {
        if header(line) && same_name(trim(line.get(1..line.len().saturating_sub(1)).absent_default(Absent::PastEnd)), change.section)? {
            start = Some(at);
            break;
        }
    }
    match start {
        Some(start) => edit_section(&mut lines, start, change)?,
        None => {
            if let (Some(key), Some(value)) = (change.key, change.value) {
                lines.push(bracketed(change.section));
                lines.push(pair(key, value));
            }
        }
    }
    Ok(lines.into_iter().flat_map(|mut line| {
        line.extend_from_slice(&[0x0D, 0x0A]);
        line
    }).collect())
}

/// `start` の行から始まる節を替える。
fn edit_section(lines: &mut Vec<Vec<u16>>, start: usize, change: Change<'_>) -> Result<(), Refusal> {
    let first = start.saturating_add(1);
    let next = lines.iter().enumerate().skip(first).find(|(_, line)| header(line)).map(|(at, _)| at);
    let end = next.map(|next| lines.iter().enumerate().take(next).skip(first).rev().find(|(_, line)| content(line)).map(|(at, _)| at.saturating_add(1)).absent(Absent::NotFound, first)).absent(Absent::Omitted, lines.len());
    let Some(key) = change.key else {
        lines.drain(start..end);
        return Ok(());
    };
    let mut found = None;
    for (at, line) in lines.iter().enumerate().take(next.absent(Absent::Omitted, lines.len())).skip(first) {
        if content(line)
            && let Some(equals) = line.iter().position(|unit| *unit == 0x3D)
            && same_name(trim(line.get(..equals).absent_default(Absent::PastEnd)), key)?
        {
            found = Some((at, equals));
            break;
        }
    }
    match (found, change.value) {
        (Some((at, equals)), Some(value)) => {
            if let Some(line) = lines.get_mut(at) {
                let rest = line.split_off(equals.saturating_add(1));
                let kept = rest.iter().rposition(|unit| !matches!(*unit, 0x20 | 0x09)).map(|last| last.saturating_add(1)).absent(Absent::NotFound, 0);
                line.extend_from_slice(value);
                line.extend_from_slice(rest.get(kept..).absent_default(Absent::PastEnd));
            }
        }
        (Some((at, _)), None) => {
            lines.remove(at);
        }
        (None, Some(value)) => lines.insert(end, pair(key, value)),
        (None, None) => {}
    }
    Ok(())
}

/// `[name]` の行。
fn bracketed(name: &[u16]) -> Vec<u16> {
    let mut line = vec![0x5B];
    line.extend_from_slice(name);
    line.push(0x5D);
    line
}

/// `key=value` の行。
fn pair(key: &[u16], value: &[u16]) -> Vec<u16> {
    let mut line = key.to_vec();
    line.push(0x3D);
    line.extend_from_slice(value);
    line
}
