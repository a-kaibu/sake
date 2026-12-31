//! `uid_map`・`gid_map` に書く文字の読み方 (Linux の `map_write`)。

use sake_num::{Absent, OrAbsent as _};

use crate::errno::Errno;

/// 一度に書けるバイト数の上限 (ページ)。
pub const MOST_BYTES: usize = 4096;
/// 対応の行の数の上限 (`UID_GID_MAP_MAX_EXTENTS`)。
pub const MOST_LINES: usize = 340;

/// 対応の一行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extent {
    /// 名前空間の中の始めの番号。
    pub first: u32,
    /// 親の名前空間の始めの番号。
    pub lower: u32,
    /// 続く番号の数。
    pub count: u32,
}

/// `isspace`。
#[must_use]
pub const fn space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r' | 0xA0)
}

/// 前の空白を飛ばす。
fn skipped(text: &[u8]) -> &[u8] {
    let start = text.iter().position(|byte| !space(*byte)).absent(Absent::NotFound, text.len());
    text.get(start..).absent(Absent::PastEnd, &[])
}

/// 頭の十進の数と残り (`simple_strtoul`。32 ビットを超える分は落ちる)。
fn number(text: &[u8]) -> (u32, &[u8]) {
    let digits = text.iter().position(|byte| !byte.is_ascii_digit()).absent(Absent::NotFound, text.len());
    let (head, rest) = text.split_at_checked(digits).absent(Absent::PastEnd, (&[], text));
    let value = head.iter().fold(0_u32, |value, digit| value.wrapping_mul(10).wrapping_add(u32::from(digit.wrapping_sub(b'0'))));
    (value, rest)
}

/// 一行を読む。
///
/// # 契約
/// - 拒む: 数が三つ空白で区切られていなければ EINVAL
fn line(text: &[u8]) -> Result<Extent, Errno> {
    let mut rest = skipped(text);
    let mut values = [0_u32; 3];
    for (index, value) in values.iter_mut().enumerate() {
        let (read, after) = number(rest);
        let last = index == 2;
        match after.first() {
            Some(byte) if space(*byte) => {}
            None if last => {}
            _ => return Err(Errno::Invalid),
        }
        *value = read;
        rest = skipped(after);
    }
    let [first, lower, count] = values;
    if rest.is_empty() { Ok(Extent { first, lower, count }) } else { Err(Errno::Invalid) }
}

/// 二つの範囲が重なるか。
const fn overlaps(first: u32, count: u32, other: u32, others: u32) -> bool {
    first <= other.saturating_add(others.saturating_sub(1)) && other <= first.saturating_add(count.saturating_sub(1))
}

/// `text` の対応の行。
///
/// # 契約
/// - 拒む: ページ以上か、行が無いか 340 を超えるか、行の形が違うか、番号が -1 か数が 0 か範囲があふれるか、
///   前の行と中か外が重なれば EINVAL
/// - 後: 行はどれも数が 1 以上で、互いに重ならない @test(sake-linux-core userns::tests::accepted_extents_never_overlap)
pub fn extents(text: &[u8]) -> Result<Vec<Extent>, Errno> {
    if text.len() >= MOST_BYTES {
        return Err(Errno::Invalid);
    }
    // (終わりの 0 までを文字列として読む)
    let text = text.split(|byte| *byte == 0).next().absent(Absent::Empty, &[]);
    let body = text.strip_suffix(b"\n").absent(Absent::NotFound, text);
    let mut found: Vec<Extent> = Vec::new();
    for row in body.split(|byte| *byte == b'\n') {
        let extent = line(row)?;
        let Extent { first, lower, count } = extent;
        if first == u32::MAX || lower == u32::MAX || first.checked_add(count).is_none() || lower.checked_add(count).is_none() || count == 0 {
            return Err(Errno::Invalid);
        }
        if found.iter().any(|held| overlaps(held.first, held.count, first, count) || overlaps(held.lower, held.count, lower, count)) || found.len() >= MOST_LINES {
            return Err(Errno::Invalid);
        }
        found.push(extent);
    }
    Ok(found)
}
