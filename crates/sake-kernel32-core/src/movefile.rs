//! `MoveFileExA`・`W` の呼び方の分け方と、`MOVEFILE_DELAY_UNTIL_REBOOT` の予定 (guest/movedelay.golden、docs/measured/kernel32.md)。

use sake_winapi::error::WinError;

pub mod call;
#[cfg(test)]
mod tests;

/// MOVEFILE_REPLACE_EXISTING。
const REPLACE_EXISTING: u32 = 0x1;
/// MOVEFILE_COPY_ALLOWED。
const COPY_ALLOWED: u32 = 0x2;
/// MOVEFILE_DELAY_UNTIL_REBOOT。
const DELAY_UNTIL_REBOOT: u32 = 0x4;
/// MOVEFILE_WRITE_THROUGH。
const WRITE_THROUGH: u32 = 0x8;
/// MOVEFILE_CREATE_HARDLINK。
const CREATE_HARDLINK: u32 = 0x10;
/// MOVEFILE_CREATE_HARDLINK の上の、意味の無いビット。
const UNKNOWN_FLAG: u32 = 0x100;

/// 名前の引数の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Given {
    /// NULL。
    Null,
    /// 空の文字列。
    Empty,
    /// 一文字以上の名前。
    Named,
}

/// 元と先の名前の引数の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Names {
    /// 元。
    pub from: Given,
    /// 先。
    pub to: Given,
}

/// 呼び出しの扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// 今すぐ移す。
    Immediate,
    /// 再起動の予定に足す。
    Postpone {
        /// 元を消す予定 (先が NULL)。
        delete: bool,
        /// 先に在るファイルを置き換える予定。
        replace: bool,
    },
    /// このエラーで FALSE。
    Refuse(WinError),
}

/// 旗 `flags` と名前の形 `names` の呼び出しの扱い。`elevated` は管理者に上げたプロセスか。`None` は測っていない呼び方。
#[must_use]
pub fn verdict(flags: u32, Names { from, to }: Names, elevated: bool) -> Option<Verdict> {
    if flags & DELAY_UNTIL_REBOOT == 0 {
        if to != Given::Null || from == Given::Null {
            return Some(Verdict::Immediate);
        }
        return (flags == 0).then_some(Verdict::Refuse(WinError::PATH_NOT_FOUND));
    }
    if flags & !(REPLACE_EXISTING | COPY_ALLOWED | DELAY_UNTIL_REBOOT | WRITE_THROUGH | CREATE_HARDLINK | UNKNOWN_FLAG) != 0 {
        return None;
    }
    let unnamed = (flags == DELAY_UNTIL_REBOOT).then_some(Verdict::Refuse(WinError::PATH_NOT_FOUND));
    if from != Given::Named {
        return unnamed;
    }
    if flags & (COPY_ALLOWED | CREATE_HARDLINK) != 0 {
        return Some(Verdict::Refuse(WinError::INVALID_PARAMETER));
    }
    if to == Given::Empty {
        return unnamed;
    }
    if !elevated {
        return Some(Verdict::Refuse(WinError::ACCESS_DENIED));
    }
    let delete = to == Given::Null;
    Some(Verdict::Postpone { delete, replace: !delete && flags & REPLACE_EXISTING != 0 })
}

/// 予定に書く道筋と、その先頭に付く印の元になる有無 (元は道筋そのもの、先は親のディレクトリが在るか)。
#[derive(Clone, Copy, Debug)]
pub struct Marked<'a> {
    /// `C:\` から始まる道筋。
    pub path: &'a str,
    /// 在るか。
    pub present: bool,
}

/// 予定の一組の文字列 (終わりの 0 を含めない)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pending {
    /// 元。
    pub source: Vec<u16>,
    /// 先。消す予定なら空。
    pub target: Vec<u16>,
}

/// 印 `*1` (在る) か `*2` (無い) と、置き換えの `!` と、NT の道筋。
fn marked(Marked { path, present }: Marked<'_>, bang: &str) -> Vec<u16> {
    let mark = if present { '1' } else { '2' };
    format!("*{mark}{bang}\\??\\{path}").encode_utf16().collect()
}

/// 元 `source` を先 `target` (`None` は消す) へ移す予定の文字列。
#[must_use]
pub fn pending(source: Marked<'_>, target: Option<Marked<'_>>, replace: bool) -> Pending {
    let bang = if replace { "!" } else { "" };
    let target = match target {
        Some(target) => marked(target, bang),
        None => Vec::new(),
    };
    Pending { source: marked(source, ""), target }
}

/// REG_MULTI_SZ の値 `existing` (値が無ければ空) に予定 `pending` を足した値。元と先をそれぞれ 0 で終え、値の終わりに 0 を置く。
#[must_use]
pub fn appended(existing: &[u16], Pending { source, target }: &Pending) -> Vec<u16> {
    let kept = match existing.split_last() {
        Some((0, kept)) => kept,
        Some(_) | None => existing,
    };
    [kept, source, &[0], target, &[0, 0]].concat()
}
