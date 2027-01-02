//! `/proc/<番号>/smaps`: 範囲ごとの量と旗の書式と、分け合うページの数え方。

use std::num::NonZeroU64;
use std::ops::Range;

use sake_num::{Absent, OrAbsent as _};

#[cfg(test)]
mod tests;

/// 置いたページの量 (バイト)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Share {
    /// 他の対応づけも持つ量。
    pub shared: u64,
    /// この対応づけだけが持つ量。
    pub own: u64,
    /// 持つ数で割って足した量 (`Pss`)。
    pub proportional: u64,
}

impl Share {
    /// 置いた量 (`Rss`)。
    ///
    /// # 契約
    /// - 後: 分け合う量と自分だけの量の和 @test(sake-linux-core smaps::tests::shares_match_counting_every_page)
    #[must_use]
    pub const fn resident(self) -> u64 {
        self.shared.saturating_add(self.own)
    }
}

/// `Pss` を数える端数の細かさ (Linux の `PSS_SHIFT`)。
const FINE: u32 = 12;

/// 内容の中の範囲 `own` を置いた対応づけの量。`all` はその内容を置いた全ての対応づけの範囲で、`own` の持ち主のものも含む。
///
/// # 契約
/// - 前: 範囲の端はページの境で、一つの対応づけの範囲は互いに重ならない @caller
/// - 後: `own` のページごとに、覆う `all` の範囲の数で分けて数えた量 @test(sake-linux-core smaps::tests::shares_match_counting_every_page)
#[must_use]
pub fn shared_among(own: &[Range<u64>], all: &[Range<u64>]) -> Share {
    let mut cuts: Vec<u64> = own.iter().chain(all).flat_map(|range| [range.start, range.end]).collect();
    cuts.sort_unstable();
    cuts.dedup();
    let mut share = Share::default();
    let mut fine = 0_u64;
    for pair in cuts.windows(2) {
        let [start, end] = pair else { continue };
        if !own.iter().any(|range| range.contains(start)) {
            continue;
        }
        let length = end.saturating_sub(*start);
        let holders = holders(all, *start);
        if holders > NonZeroU64::MIN {
            share.shared = share.shared.saturating_add(length);
        } else {
            share.own = share.own.saturating_add(length);
        }
        // (端数はページごとに切り捨てる。まとめて割ると、本物より大きくなる)
        let page = (PAGE << FINE) / holders;
        fine = fine.saturating_add(page.saturating_mul(length / PAGE));
    }
    share.proportional = fine >> FINE;
    share
}

/// 番地 `at` を覆う `all` の範囲の数。`own` の持ち主も `all` に居るので、一つ目は持ち主。
fn holders(all: &[Range<u64>], at: u64) -> NonZeroU64 {
    let mut found = 0_u64;
    for range in all {
        if range.contains(&at) {
            found = found.saturating_add(1);
        }
    }
    NonZeroU64::new(found).absent(Absent::Omitted, NonZeroU64::MIN)
}

/// `VmFlags` の旗。並びは Linux のビットの順。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Flag {
    /// 読める。
    Read,
    /// 書ける。
    Write,
    /// 実行できる。
    Execute,
    /// 分け合う。
    Shared,
    /// 読めるようにできる。
    MayRead,
    /// 書けるようにできる。
    MayWrite,
    /// 実行できるようにできる。
    MayExecute,
    /// 分け合うようにできる。
    MayShare,
    /// 下へ伸びる。
    GrowsDown,
    /// ページ番号だけの対応づけ。
    Frames,
    /// メモリに固定した。
    Locked,
    /// 装置の対応づけ。
    Device,
    /// 順に読む。
    Sequential,
    /// ばらばらに読む。
    Random,
    /// fork で子へ写さない。
    DontCopy,
    /// 広げられない。
    Fixed,
    /// 量を数えた。
    Accounted,
    /// 量を数えない。
    Unreserved,
    /// fork した子では 0。
    WipeOnFork,
    /// コアに書かない。
    Undumped,
    /// 大きなページを使う。
    HugeWanted,
    /// 大きなページを使わない。
    HugeUnwanted,
    /// まとめてよい。
    Mergeable,
}

impl Flag {
    /// 二字の呼び名。
    const fn name(self) -> &'static str {
        match self {
            Flag::Read => "rd",
            Flag::Write => "wr",
            Flag::Execute => "ex",
            Flag::Shared => "sh",
            Flag::MayRead => "mr",
            Flag::MayWrite => "mw",
            Flag::MayExecute => "me",
            Flag::MayShare => "ms",
            Flag::GrowsDown => "gd",
            Flag::Frames => "pf",
            Flag::Locked => "lo",
            Flag::Device => "io",
            Flag::Sequential => "sr",
            Flag::Random => "rr",
            Flag::DontCopy => "dc",
            Flag::Fixed => "de",
            Flag::Accounted => "ac",
            Flag::Unreserved => "nr",
            Flag::WipeOnFork => "wf",
            Flag::Undumped => "dd",
            Flag::HugeWanted => "hg",
            Flag::HugeUnwanted => "nh",
            Flag::Mergeable => "mg",
        }
    }
}

/// 一つの範囲の、行の後に続く内容。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    /// 範囲の長さ。
    pub size: u64,
    /// 置いたページの量。
    pub share: Share,
    /// ファイルの無い自分だけのページか (`Anonymous` に数える)。
    pub anonymous: bool,
    /// メモリに固定した所か。
    pub locked: bool,
    /// `VmFlags` の旗。
    pub flags: Vec<Flag>,
}

impl Block {
    /// `smaps` の一つの範囲の、行の後の欄。大きなページと交換と KSM は無い。
    ///
    /// # 契約
    /// - 後: Linux の欄の順と幅で、量は KiB @test(sake-linux-core smaps::tests::a_block_is_written_like_linux)
    #[must_use]
    pub fn text(&self) -> Vec<u8> {
        let Share { shared, own, proportional } = self.share;
        let resident = self.share.resident();
        let mut flags = self.flags.clone();
        flags.sort_unstable();
        let fields = [
            ("Size", self.size),
            ("KernelPageSize", PAGE),
            ("MMUPageSize", PAGE),
            ("Rss", resident),
            ("Pss", proportional),
            ("Pss_Dirty", proportional),
            ("Shared_Clean", 0),
            ("Shared_Dirty", shared),
            ("Private_Clean", 0),
            ("Private_Dirty", own),
            ("Referenced", resident),
            ("Anonymous", if self.anonymous { resident } else { 0 }),
            ("KSM", 0),
            ("LazyFree", 0),
            ("AnonHugePages", 0),
            ("ShmemPmdMapped", 0),
            ("FilePmdMapped", 0),
            ("Shared_Hugetlb", 0),
            ("Private_Hugetlb", 0),
            ("Swap", 0),
            ("SwapPss", 0),
            ("Locked", if self.locked { proportional } else { 0 }),
        ];
        let mut text = String::new();
        for (name, bytes) in fields {
            let label = format!("{name}:");
            let kilobytes = bytes >> 10;
            text.push_str(&format!("{label:<16}{kilobytes:>8} kB\n"));
        }
        text.push_str("THPeligible:           0\nVmFlags: ");
        for flag in flags {
            text.push_str(flag.name());
            text.push(' ');
        }
        text.push('\n');
        text.into_bytes()
    }
}

/// ページの大きさ。
const PAGE: u64 = 4096;
