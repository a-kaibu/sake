//! 二つの輪と要求の並びを置くメモリの形。Linux 6.8 と同じ欄の場所。

use sake_num::{Absent, OrAbsent as _};

use super::flags;

/// 輪の先頭 (`struct io_rings`) の、答えの並びの始まり。
pub(super) const CQES: u32 = 64;
/// 輪の欄の場所。
pub(super) const SQ_HEAD: u64 = 0;
pub(super) const SQ_TAIL: u64 = 4;
pub(super) const CQ_HEAD: u64 = 8;
pub(super) const CQ_TAIL: u64 = 12;
pub(super) const SQ_MASK: u64 = 16;
pub(super) const CQ_MASK: u64 = 20;
pub(super) const SQ_ENTRIES: u64 = 24;
pub(super) const CQ_ENTRIES: u64 = 28;
pub(super) const SQ_DROPPED: u64 = 32;
pub(super) const CQ_FLAGS: u64 = 40;
pub(super) const SQ_FLAGS: u64 = 36;
/// `IORING_CQ_EVENTFD_DISABLED`。
pub(super) const EVENTFD_DISABLED: u32 = 1;
/// `IORING_SQ_CQ_OVERFLOW`。
pub(super) const OVERFLOWED: u32 = 1 << 1;
/// 番号の列の前を揃える幅 (キャッシュの行)。
const LINE: u32 = 64;
/// ページの大きさ。
const PAGE: u64 = 4096;

/// ゲストと分け合うメモリの、輪の組の二つの部分。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    /// 二つの輪の先頭と答えと番号の列。
    Rings,
    /// 要求の並び。
    Entries,
}

impl Part {
    /// 分け合うメモリの中の番号。バッファの輪の置き場所はこの後ろ。
    ///
    /// # 契約
    /// - 後: 部分ごとに違う @test(sake-linux-core uring::tests::only_the_documented_offsets_map)
    #[must_use]
    pub const fn index(self) -> u32 {
        match self {
            Part::Rings => 0,
            Part::Entries => 1,
        }
    }
}

/// `mmap` の位置が指す部分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Region {
    /// 輪 (`IORING_OFF_SQ_RING` と `IORING_OFF_CQ_RING` は同じ内容)。
    Rings,
    /// 要求の並び (`IORING_OFF_SQES`)。
    Entries,
    /// 組の、カーネルが取ったバッファの輪 (`IORING_OFF_PBUF_RING`)。
    BufferRing(u16),
}

/// `mmap` の位置のうち部分を選ぶ所 (`IORING_OFF_MMAP_MASK`)。
const WHICH: u64 = 0xF800_0000;
/// バッファの輪の部分 (`IORING_OFF_PBUF_RING`)。
const BUFFER_RINGS: u64 = 0x8000_0000;
/// バッファの輪の位置の中の、組の始まるビット (`IORING_OFF_PBUF_SHIFT`)。
const GROUP_SHIFT: u32 = 16;

/// `mmap` の位置 `offset` の指す部分。他の位置は `None`。
///
/// # 契約
/// - 後: 三つの決まった位置と、バッファの輪の範囲だけ @test(sake-linux-core uring::tests::only_the_documented_offsets_map)
#[must_use]
pub fn region(offset: u64) -> Option<Region> {
    match offset {
        0 | 0x800_0000 => Some(Region::Rings),
        0x1000_0000 => Some(Region::Entries),
        _ if offset & WHICH == BUFFER_RINGS => u16::try_from((offset & !WHICH) >> GROUP_SHIFT).ok().map(Region::BufferRing),
        _ => None,
    }
}

/// 一つの輪の組の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    requests: u32,
    completions: u32,
    flags: u32,
}

impl Layout {
    /// 2 の冪の要素の数を持つ形。
    pub(super) const fn new(requests: u32, completions: u32, flags: u32) -> Layout {
        Layout { requests, completions, flags }
    }

    /// 要求の輪の要素の数。
    #[must_use]
    pub const fn requests(self) -> u32 {
        self.requests
    }

    /// 完了の輪の要素の数。
    #[must_use]
    pub const fn completions(self) -> u32 {
        self.completions
    }

    /// 要求一つのバイト数。
    #[must_use]
    pub const fn entry_size(self) -> u32 {
        if self.flags & flags::SQE128 == 0 { 64 } else { 128 }
    }

    /// 答え一つのバイト数。
    #[must_use]
    pub const fn completion_size(self) -> u32 {
        if self.flags & flags::CQE32 == 0 { 16 } else { 32 }
    }

    /// 輪の先頭と答えの並びの終わり。Linux は先頭と 16 バイトの答えの大きさを足し、32 バイトの答え (`CQE32`) ではその和を
    /// 二倍にする (先頭の分も二倍になる)。
    const fn answers_end(self) -> u32 {
        let narrow = CQES.saturating_add(self.completions.saturating_mul(16));
        if self.flags & flags::CQE32 == 0 { narrow } else { narrow.saturating_mul(2) }
    }

    /// 番号の列の場所。持たないなら `None`。
    ///
    /// # 契約
    /// - 後: 答えの並びの後ろの、行の境 @test(sake-linux-core uring::tests::rings_are_powers_of_two_within_the_limits)
    #[must_use]
    pub const fn array(self) -> Option<u32> {
        if self.flags & flags::NO_SQARRAY != 0 {
            return None;
        }
        Some(self.answers_end().div_ceil(LINE).saturating_mul(LINE))
    }

    /// 部分 `part` のバイト数。
    #[must_use]
    pub fn bytes(self, part: Part) -> u64 {
        match part {
            Part::Rings => self.array().map(|array| u64::from(array).saturating_add(u64::from(self.requests).saturating_mul(4))).absent(Absent::Omitted, u64::from(self.answers_end())),
            Part::Entries => u64::from(self.requests).saturating_mul(u64::from(self.entry_size())),
        }
    }

    /// 部分 `part` を置くページのバイト数。
    ///
    /// # 契約
    /// - 後: ページの倍数で、内容の全てが入る @test(sake-linux-core uring::tests::rings_are_powers_of_two_within_the_limits)
    #[must_use]
    pub fn pages(self, part: Part) -> u64 {
        self.bytes(part).div_ceil(PAGE).saturating_mul(PAGE)
    }
}
