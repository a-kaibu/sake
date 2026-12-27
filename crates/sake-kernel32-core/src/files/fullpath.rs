//! 完全な名前の畳み方 (GetFullPathName)。
//!
//! 名前を開かずに、文字だけで畳む (guest/fullname.golden・guest/fullpathw.golden)。
//! - 頭は、`\\サーバー\共有`、`\\?\`・`\\.\`、`X:\`、`\` (現在のドライブ)、`X:` (現在のドライブなら現在のディレクトリ、他は大文字にした
//!   ドライブの根)、他は現在のディレクトリ。`..` は頭より上へ行かない。
//! - 区切りは `\` と `/` で、`\` にして続きを一つにする。
//! - 終わりの部分は点と空白を全て落とし (空になれば区切りで終わる名前)、途中の部分は前が点でない終わりの点を一つだけ落とす。
//! - DOS のデバイスの名前 (終わりの点・空白・コロンを除いて比べる) は `\\.\` を付けただけの名前になる。道筋の中では `NUL` だけがデバイス。
//! - 使えない字 (`*`・`?`) も無いドライブもそのまま。

use sake_num::{Absent, OrAbsent as _};

use super::name::{BACKSLASH, COLON, DOT, SPACE, ascii_eq, is_device, separator};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// W 版の名前の単位の数の上限 (UNICODE_STRING に入る長さ)。
pub const MOST_UNITS: usize = 32766;

/// `\\.\`。
const DEVICE: &[u16] = &[BACKSLASH, BACKSLASH, DOT, BACKSLASH];

/// `?`。
const QUESTION: u16 = 0x3F;

/// 完全な名前 (T は UTF-16 の単位か ANSI のバイト、終わりの 0 を含めない)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Full<T> {
    /// 名前。
    pub bytes: Vec<T>,
    /// 最後の部分の始まりの位置。頭だけの名前、区切りで終わる名前、デバイスの名前には無い。
    pub part: Option<usize>,
    /// 畳む前の、頭から名前の終わりまでの UTF-16 の長さ (デバイスの名前は 0)。
    pub joined: usize,
}

/// 名前の頭: そこより上へは戻らない部分と、その後に続く部分。
struct Rooted<'a> {
    /// 頭 (区切りで終わるか、`\\サーバー\共有`)。
    root: Vec<u16>,
    /// 頭の後の、現在のディレクトリの部分。
    base: Vec<u16>,
    /// 名前の残り。
    rest: &'a [u16],
    /// 畳む前の、頭から名前の終わりまでの長さ。
    joined: usize,
}

/// `text` の `at` からの部分 (次の区切りまで) の終わりの位置。
///
/// # 契約
/// - 後: `at` 以後の最初の区切りの位置、無ければ長さ @test(sake::guests fullname::the_default_host_matches_windows)
fn part_end(text: &[u16], at: usize) -> usize {
    text.iter().skip(at).position(|&unit| separator(unit)).map(|len| at.saturating_add(len)).absent(Absent::NotFound, text.len())
}

/// 名前 `name` の頭と残り。
///
/// # 契約
/// - 後: 上の頭の規則の [`Rooted`] @test(sake::guests fullname::the_default_host_matches_windows)
fn rooted<'a>(name: &'a [u16], here: &[u16]) -> Rooted<'a> {
    let at = |index: usize| name.get(index).copied();
    let is_separator = |index: usize| at(index).is_some_and(separator);
    let (drive_root, base) = here.split_at_checked(3).absent(Absent::PastEnd, (here, &[]));
    let after = |from: usize| name.get(from..).absent_default(Absent::PastEnd);
    // 頭が名前に書いてあれば、長さは名前の長さ。
    let absolute = |root: Vec<u16>, from: usize| Rooted { root, base: Vec::new(), rest: after(from), joined: name.len() };
    // 書いていない頭は、続く部分との間に区切りを足す。
    let relative = |root: Vec<u16>, base: &[u16], from: usize| {
        let head = root.len().saturating_add(if base.is_empty() { 0 } else { base.len().saturating_add(1) });
        Rooted { root, base: base.to_vec(), rest: after(from), joined: head.saturating_add(after(from).len()) }
    };
    if is_separator(0) && is_separator(1) {
        if let Some(mark @ (DOT | QUESTION)) = at(2)
            && (is_separator(3) || at(3).is_none())
        {
            return absolute(vec![BACKSLASH, BACKSLASH, mark, BACKSLASH], 4);
        }
        let share = part_end(name, part_end(name, 2).saturating_add(1));
        let written = name.get(..share).absent_default(Absent::PastEnd);
        return absolute(written.iter().map(|&unit| if separator(unit) { BACKSLASH } else { unit }).collect(), share);
    }
    if is_separator(0) {
        return relative(drive_root.to_vec(), &[], 1);
    }
    if let (Some(drive), Some(COLON)) = (at(0), at(1)) {
        if is_separator(2) {
            return absolute(vec![drive, COLON, BACKSLASH], 3);
        }
        if upper(drive) != upper(drive_root.first().copied().absent_default(Absent::Empty)) {
            // 他のドライブの現在のディレクトリは、移っていなければその根 (sake のドライブは C: だけ)。
            return relative(vec![upper(drive), COLON, BACKSLASH], &[], 2);
        }
        return relative(drive_root.to_vec(), base, 2);
    }
    relative(drive_root.to_vec(), base, 0)
}

/// ASCII の小文字を大文字にした単位。
///
/// # 契約
/// - 後: `a` から `z` は大文字、他はそのまま @kani(full_path_parts)
const fn upper(unit: u16) -> u16 {
    if matches!(unit, 0x61..=0x7A) { unit ^ 0x20 } else { unit }
}

/// 途中の部分 `part` の残す長さ: 前が点でない終わりの点を一つだけ落とす。
///
/// # 契約
/// - 後: 2 単位以上で終わりが点、その前が点でなければ長さ - 1、他は長さ @test(sake::guests fullpathw::the_default_host_matches_windows) @kani(full_path_parts)
const fn inner_len(part: &[u16]) -> usize {
    match part {
        [.., before, DOT] if *before != DOT => part.len().saturating_sub(1),
        _ => part.len(),
    }
}

/// 終わりの部分 `part` の残す長さ: 終わりの点と空白を全て落とす。
///
/// # 契約
/// - 後: 点でも空白でもない最後の単位の次の位置、無ければ 0 @test(sake::guests fullpathw::the_default_host_matches_windows) @kani(full_path_parts)
fn last_len(part: &[u16]) -> usize {
    part.iter().rposition(|unit| !matches!(*unit, DOT | SPACE)).map(|at| at.saturating_add(1)).absent(Absent::NotFound, 0)
}

/// 名前 `name` が DOS のデバイスなら、そのデバイスの名前。
///
/// # 契約
/// - 拒む: 拡張子の付いたものと UNC と `\\.\`・`\\?\` の名前は `None`
/// - 後: 終わりの点・空白・コロンを除いた名前の全体がデバイスの名前か、ドライブか現在のディレクトリからの名前の最後の部分が `NUL` なら、その部分 @test(sake::guests fullname::the_default_host_matches_windows)
fn device(name: &[u16]) -> Option<&[u16]> {
    let kept = name.iter().rposition(|unit| !matches!(*unit, DOT | SPACE | COLON)).map(|at| at.saturating_add(1)).absent(Absent::NotFound, 0);
    let name = name.get(..kept).absent_default(Absent::PastEnd);
    if name.iter().take(2).filter(|&&unit| separator(unit)).count() == 2 {
        return None;
    }
    if is_whole(name) && !name.contains(&DOT) && (is_device(name) || raised_port(name)) {
        return Some(name);
    }
    let last = name.rsplit(|&unit| separator(unit)).next().absent(Absent::Empty, name);
    let last = if is_whole(name) && last.get(1) == Some(&COLON) { last.get(2..).absent_default(Absent::PastEnd) } else { last };
    ascii_eq(last, b"NUL").then_some(last)
}

/// 名前 `name` に区切りが無いか。
fn is_whole(name: &[u16]) -> bool {
    !name.iter().copied().any(separator)
}

/// 名前 `name` が、番号を上付きの 1・2・3 で書いたポートの名前か。
///
/// # 契約
/// - 後: `COM` か `LPT` (大文字と小文字を区別しない) に U+00B9・U+00B2・U+00B3 の一つが続く @test(sake::guests fullname::the_default_host_matches_windows)
fn raised_port(name: &[u16]) -> bool {
    let (head, digit) = name.split_at_checked(3).absent(Absent::PastEnd, (name, &[]));
    (ascii_eq(head, b"COM") || ascii_eq(head, b"LPT")) && matches!(digit, [0xB9 | 0xB2 | 0xB3])
}

/// UTF-16 の名前 `name` の、現在のディレクトリ `current` での完全な名前。
///
/// # 契約
/// - 拒む: 空か空白だけの名前と、畳む前の長さが 32766 単位を超える名前は `None`
/// - 後: 上の規則で畳んだ名前と、最後の部分の始まり。`current` は `C:\` で始まる現在のディレクトリの単位 @test(folding_is_stable) @test(sake::guests fullname::the_default_host_matches_windows) @test(sake::guests fullpathw::the_default_host_matches_windows)
#[must_use]
pub fn fold(name: &[u16], current: &[u16]) -> Option<Full<u16>> {
    if name.iter().all(|&unit| unit == SPACE) {
        return None;
    }
    if let Some(part) = device(name) {
        return Some(Full { bytes: [DEVICE, part].concat(), part: None, joined: 0 });
    }
    let Rooted { root, base, rest, joined } = rooted(name, current);
    if joined > MOST_UNITS {
        return None;
    }
    let mut parts: Vec<&[u16]> = Vec::new();
    for part in base.split(|&unit| unit == BACKSLASH) {
        if !part.is_empty() {
            parts.push(part);
        }
    }
    let pieces: Vec<&[u16]> = rest.split(|&unit| separator(unit)).collect();
    let mut trailing = false;
    for (at, &piece) in pieces.iter().enumerate() {
        let last = at.saturating_add(1) == pieces.len();
        match piece {
            // 終わりの空の部分は、名前の残りがあるときだけ区切りで終わる名前にする (`dir\`)。`X:\` の根はもとから区切りで終わる。
            [] => trailing = last && !rest.is_empty(),
            [DOT] => {}
            [DOT, DOT] => {
                parts.pop();
            }
            _ => {
                parts.push(if last { piece } else { piece.get(..inner_len(piece)).absent_default(Absent::PastEnd) });
            }
        }
    }
    let mut units = root;
    let mut part = None;
    for piece in &parts {
        if units.last() != Some(&BACKSLASH) {
            units.push(BACKSLASH);
        }
        part = Some(units.len());
        units.extend_from_slice(piece);
    }
    if trailing && units.last() != Some(&BACKSLASH) {
        units.push(BACKSLASH);
    }
    // 終わりの点と空白は、`.` と `..` を畳んだ後の名前から落ちる (`a \.` は `a`)。
    units.truncate(last_len(&units));
    if units.last() == Some(&BACKSLASH) {
        part = None;
    }
    Some(Full { bytes: units, part, joined })
}
