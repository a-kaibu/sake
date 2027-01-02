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

/// 帯の画素の大きさと行の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bits {
    /// 画素のバイト数。
    pub len: u32,
    /// 行の数。
    pub rows: u32,
}

impl Bits {
    /// 一行のバイト数。
    ///
    /// # 契約
    /// - 後: バイト数を行の数で割った商。行が無ければ 0 @test(sake-comctl32-core::stream tests::a_row_is_the_share_of_one_line)
    #[must_use]
    pub fn row(self) -> u32 {
        self.len.checked_div(self.rows).absent(Absent::DividedByZero, 0)
    }
}

/// 残りの画素と、今読めたバイト数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    /// 読む前の残り。
    pub left: u32,
    /// 読めた数。
    pub got: u32,
}

impl Progress {
    /// 読んだ後の残り。
    ///
    /// # 契約
    /// - 後: 残りから読めた数を引いた数 (0 より下がらない) @test(sake-comctl32-core::stream tests::reading_lowers_what_is_left)
    #[must_use]
    pub const fn remaining(self) -> u32 {
        self.left.saturating_sub(self.got)
    }
}

/// 流れの見出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Head {
    /// 画像の数。
    pub count: u32,
    /// 帯が持てる画像の数。
    pub capacity: u32,
    /// 帯を伸ばすときに増やす数 (符号を広げた cGrow)。
    pub grow: u32,
    /// 画像の幅と高さ。
    pub size: [u32; 2],
    /// 背景の色。
    pub background: u32,
    /// 並びの形。
    pub kind: Kind,
}

/// 並びの形 (見出しの ILC_* の印)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Kind {
    /// ILC_COLORDDB と ILC_MASK (0x10FF): 装置のビットマップとマスク。
    Device,
    /// ILC_COLOR32 と ILC_MASK (0x21): DIB セクションとマスク。
    SectionMasked,
    /// ILC_COLOR32 (0x20): DIB セクションだけ。
    Section,
}

impl Kind {
    /// 読んだ並びを `ImageList_Write` が書くときの ILC_* の印。
    ///
    /// # 契約
    /// - 後: 装置の形は 0x10FF、マスクのある DIB セクションは 0x1021、マスクの無いものは 0x20 @test(sake-comctl32-core::stream tests::read_lists_write_their_flags)
    #[must_use]
    pub const fn written_flags(self) -> u32 {
        match self {
            Self::Device => 0x10FF,
            Self::SectionMasked => 0x1021,
            Self::Section => 0x0020,
        }
    }
}

/// 帯。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Strip {
    /// 色。
    Color,
    /// マスク。
    Mask,
}

/// 流れの中の、次に読む部分。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Part {
    /// 見出し。
    Head,
    /// 帯の BITMAPFILEHEADER。
    File(Strip),
    /// 帯の BITMAPINFOHEADER。
    Info(Strip),
    /// 帯の色表。
    Table(Strip),
    /// 帯の画素。
    Bits(Strip),
    /// 終わりの 22 バイト。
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

/// 見出しの符号付きの 16 ビットの欄 `half` を 32 ビットへ広げた値。
const fn signed(half: u32) -> u32 {
    let [low, high, ..] = half.to_le_bytes();
    let sign = if high & 0x80 == 0 { 0 } else { 0xFF };
    u32::from_le_bytes([low, high, sign, sign])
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
    Opening::Head(Head { count: half(4), capacity, grow: signed(half(8)), size, background: read_le(bytes, 14, 4).absent(Absent::PastEnd, 0), kind })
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
