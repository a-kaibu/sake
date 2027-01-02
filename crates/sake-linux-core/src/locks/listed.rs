//! `/proc/locks` の行。

use std::fmt::Write as _;

use super::END;

/// 鍵の出し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// `flock` の鍵。
    Flock,
    /// プロセスの範囲の鍵。
    Posix,
    /// 開いたものの範囲の鍵。
    Ofd,
}

impl Family {
    /// 二つ目の欄。
    const fn name(self) -> &'static str {
        match self {
            Family::Flock => "FLOCK ",
            Family::Posix => "POSIX ",
            Family::Ofd => "OFDLCK",
        }
    }
}

/// 鍵一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    /// 出し方。
    pub family: Family,
    /// 独り占めか。
    pub exclusive: bool,
    /// 取ったプロセス。開いたものの範囲の鍵は持たず、-1 と書く。
    pub pid: Option<u32>,
    /// 範囲の最初のバイト。
    pub first: u64,
    /// 範囲の最後のバイト。ファイルの終わりまでなら `OFFSET_MAX` 以上。
    pub last: u64,
}

/// 鍵の付くファイル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inode {
    /// 置いてある装置 (`dev_t`)。
    pub device: u32,
    /// inode の番号。
    pub number: u64,
}

/// 持たれている鍵と、それを待つ鍵。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listing {
    /// 持たれている鍵。
    pub line: Line,
    /// 付くファイル。
    pub file: Inode,
    /// 待っている鍵。
    pub waiters: Vec<Line>,
}

/// `/proc/locks` の中身。待っている行は、待たせる鍵と同じ番号で `->` が付く。
#[must_use]
pub fn listed(locks: &[Listing]) -> Vec<u8> {
    let mut text = String::new();
    for (number, held) in (1_u64..).zip(locks) {
        push(&mut text, number, "", held.line, held.file);
        for &waiter in &held.waiters {
            push(&mut text, number, "-> ", waiter, held.file);
        }
    }
    text.into_bytes()
}

fn push(text: &mut String, number: u64, arrow: &str, line: Line, file: Inode) {
    let kind = if line.exclusive { "WRITE" } else { "READ" };
    let pid = match line.pid {
        Some(pid) => i64::from(pid),
        None => -1,
    };
    let end = if line.last >= END { String::from("EOF") } else { line.last.to_string() };
    let (major, minor) = split(file.device);
    let written = writeln!(text, "{number}: {arrow}{} ADVISORY  {kind} {pid} {major:02x}:{minor:02x}:{} {} {end}", line.family.name(), file.number, line.first);
    debug_assert!(written.is_ok(), "文字列への書き込みは失敗しない");
}

/// `dev_t` の大きい番号と小さい番号。
const fn split(device: u32) -> (u32, u32) {
    ((device >> 8) & 0xfff, (device & 0xff) | ((device >> 12) & 0xfff00))
}
