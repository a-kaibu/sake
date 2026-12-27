//! ImageList_Read が読む流れの見出しと、読む部分の順。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;

/// 見出しの大きさ。
pub const HEAD_LEN: u32 = 28;

/// BITMAPFILEHEADER の大きさ。
pub const FILE_LEN: u32 = 14;

/// BITMAPINFOHEADER の大きさ。
pub const INFO_LEN: u32 = 40;

/// ILC_COLORDDB の並びの終わりに読む大きさ。
pub const TAIL_LEN: u32 = 22;

/// 画素を一度に読む大きさの上限。
pub const CHUNK: u32 = 4096;

/// 見出しの目印 (`IL`)。
pub const MAGIC: u32 = 0x4C49;

/// 見出しの版。
pub const VERSION: u32 = 0x0101;

/// 流れの見出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Head {
    /// 画像の数。
    #[save(1)]
    pub count: u32,
    /// 帯が持てる画像の数。
    #[save(2)]
    pub capacity: u32,
    /// 画像の幅と高さ。
    #[save(3)]
    pub size: [u32; 2],
    /// 背景の色。
    #[save(4)]
    pub background: u32,
    /// 並びの形。
    #[save(5)]
    pub kind: Kind,
}

/// 並びの形 (見出しの ILC_* の印)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Kind {
    /// ILC_COLORDDB と ILC_MASK (0x10FF): 装置のビットマップとマスク。
    #[save(1)]
    Device,
    /// ILC_COLOR32 と ILC_MASK (0x21): DIB セクションとマスク。
    #[save(2)]
    SectionMasked,
    /// ILC_COLOR32 (0x20): DIB セクションだけ。
    #[save(3)]
    Section,
}

/// 帯。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Strip {
    /// 色。
    #[save(1)]
    Color,
    /// マスク。
    #[save(2)]
    Mask,
}

/// 流れの中の、次に読む部分。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Part {
    /// 見出し。
    #[save(1)]
    Head,
    /// 帯の BITMAPFILEHEADER。
    #[save(2)]
    File(#[save(1)] Strip),
    /// 帯の BITMAPINFOHEADER。
    #[save(3)]
    Info(#[save(1)] Strip),
    /// 帯の色表。
    #[save(4)]
    Table(#[save(1)] Strip),
    /// 帯の画素。
    #[save(5)]
    Bits(#[save(1)] Strip),
    /// 終わりの 22 バイト。
    #[save(6)]
    Tail,
}

/// 見出しの読み方の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opening {
    /// 並びの見出し。
    Head(Head),
    /// 目印か版が違う (NULL)。
    Refused,
    /// Windows で測っていない形。
    Unmeasured,
}

/// 28 バイトの見出し `bytes` の読み方。
///
/// # 契約
/// - 後: 目印が `IL` で版が 0x0101 でなければ `Refused`、印が 0x10FF・0x21・0x20 の他か、大きさか持てる数が 0 なら `Unmeasured`、他は欄の値 @kani(imagelist_opening) @test(sake::guests imagelist::the_default_host_matches_windows)
#[must_use]
pub fn opening(bytes: &[u8]) -> Opening {
    let half = |at: usize| read_le(bytes, at, 2).absent(Absent::PastEnd, 0);
    if half(0) != MAGIC || half(2) != VERSION {
        return Opening::Refused;
    }
    let kind = match half(18) {
        0x10FF => Kind::Device,
        0x0021 => Kind::SectionMasked,
        0x0020 => Kind::Section,
        _ => return Opening::Unmeasured,
    };
    let (capacity, size) = (half(6), [half(10), half(12)]);
    if capacity == 0 || size.contains(&0) {
        return Opening::Unmeasured;
    }
    Opening::Head(Head { count: half(4), capacity, size, background: read_le(bytes, 14, 4).absent(Absent::PastEnd, 0), kind })
}

/// 部分 `part` を読み終えた後の部分。
///
/// # 契約
/// - 拒む: 最後の部分の後は `None`
/// - 後: 見出し、色の帯、(`Section` でなければ) マスクの帯、(`Device` なら) 終わりの 22 バイトの順。帯は BITMAPFILEHEADER・BITMAPINFOHEADER・(`indexed` なら) 色表・画素の順 @kani(imagelist_order) @test(sake::guests imagelist::the_default_host_matches_windows)
#[must_use]
pub const fn after(part: Part, kind: Kind, indexed: bool) -> Option<Part> {
    match (part, kind) {
        (Part::Head, _) => Some(Part::File(Strip::Color)),
        (Part::File(strip), _) => Some(Part::Info(strip)),
        (Part::Info(strip), _) => Some(if indexed { Part::Table(strip) } else { Part::Bits(strip) }),
        (Part::Table(strip), _) => Some(Part::Bits(strip)),
        (Part::Bits(Strip::Color), Kind::Device | Kind::SectionMasked) => Some(Part::File(Strip::Mask)),
        (Part::Bits(Strip::Mask), Kind::Device) => Some(Part::Tail),
        (Part::Bits(Strip::Color), Kind::Section) | (Part::Bits(Strip::Mask), Kind::SectionMasked | Kind::Section) | (Part::Tail, _) => None,
    }
}

/// まだ読んでいない画素。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unread {
    /// 一行のバイト数。
    pub row: u32,
    /// 残りのバイト数。
    pub left: u32,
}

/// まだ読んでいない画素のうち、一度に読む大きさ。
///
/// # 契約
/// - 拒む: 一行が 0 か 4096 を超えれば (測っていない) `None`
/// - 後: 4096 に入る行の数だけのバイト数と残りの小さい方 @kani(imagelist_chunk) @test(sake::guests imagelist::the_default_host_matches_windows)
#[must_use]
pub fn chunk(Unread { row, left }: Unread) -> Option<u32> {
    let whole = CHUNK.checked_div(row)?.checked_mul(row)?;
    if whole == 0 { None } else { Some(if left < whole { left } else { whole }) }
}

/// 切れ端 `bytes` の `at` からの `count` バイト (4 まで) を下から並べた数。届かなければ `None`。
fn read_le(bytes: &[u8], at: usize, count: usize) -> Option<u32> {
    let part = bytes.get(at..at.checked_add(count)?)?;
    Some(part.iter().rev().fold(0, |sum, &byte| sum << 8 | u32::from(byte)))
}

#[cfg(test)]
mod tests;
