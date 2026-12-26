//! GetProcessMemoryInfo の構造体 (PROCESS_MEMORY_COUNTERS と、その後の版) のバイト列 (guest/procmem.golden)。
//!
//! 渡した長さに収まる一番新しい版を書き、cb の欄はその版の長さになる。後の版は、前の版の後ろに欄を足したもの。

use sake_num::Clamped as _;
use sake_save::Save;

use super::pages::PAGE;

#[cfg(test)]
mod tests;

/// 書く量。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Counters {
    /// ページフォルトの数。
    pub faults: u32,
    /// 作業セット (バイト)。
    pub working: u64,
    /// 作業セットの最大。
    pub peak_working: u64,
}

/// 使ったメモリの、今の量からは分からない分。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Save)]
pub struct Usage {
    /// 外す前の作業セットの最大。
    #[save(1)]
    peak: u64,
    /// 外して返した量の和。
    #[save(2)]
    returned: u64,
}

/// ページを外す前と後の作業セット (バイト)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shrink {
    /// 外す直前。
    pub before: u64,
    /// 外した後。
    pub after: u64,
}

impl Usage {
    /// ページを外したことを覚える。
    ///
    /// # 契約
    /// - 後: 最大を `before` 以上にし、減った量を返した量に足す @test(returned_pages_stay_in_the_peak_and_the_faults)
    /// - 変える: self
    pub fn note(&mut self, Shrink { before, after }: Shrink) {
        self.peak = self.peak.max(before);
        self.returned = self.returned.saturating_add(before.saturating_sub(after));
    }

    /// 作業セットが `current` バイトの今の量。
    ///
    /// # 契約
    /// - 後: フォルトは今と返した分のページの数、最大は覚えた最大と今の大きい方 @test(returned_pages_stay_in_the_peak_and_the_faults)
    #[must_use]
    pub fn counters(self, current: u64) -> Counters {
        let faults = u32::clamped(current.saturating_add(self.returned).div_euclid(u64::from(PAGE)));
        Counters { faults, working: current, peak_working: self.peak.max(current) }
    }
}

/// 呼び出し元の語の幅。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Width {
    /// 32 ビット。
    Four,
    /// 64 ビット。
    Eight,
}

impl Width {
    /// SIZE_T のバイト数。
    ///
    /// # 契約
    /// - 後: 4 か 8 @test(the_newest_version_that_fits_is_written)
    #[must_use]
    pub const fn bytes(self) -> usize {
        match self {
            Width::Four => 4,
            Width::Eight => 8,
        }
    }
}

/// 版ごとの全体の長さ: 欄の 2 つの DWORD の後に、SIZE_T が 8 個 (初めの版)、9 個 (_EX)、_EX2 は SIZE_T 10 個と ULONG64 一つ。
///
/// # 契約
/// - 後: 短い順の三つの版の長さ @test(the_newest_version_that_fits_is_written)
#[must_use]
pub const fn versions(width: Width) -> [usize; 3] {
    match width {
        Width::Four => [40, 44, 56],
        Width::Eight => [72, 80, 96],
    }
}

/// `cb` バイトの入れ物に書くバイト列。
///
/// # 契約
/// - 拒む: 初めの版より短ければ `None`
/// - 後: `cb` に収まる一番新しい版。先頭は版の長さ、次はページフォルトの数。プールの欄は 0、頁ファイルと専有の量は作業セットと同じ、
///   共有の確定は 0 @test(the_newest_version_that_fits_is_written)
///
/// 篩型で絞らない: 長さはゲストの値で、u32 の全ての値をとる
#[must_use]
pub fn bytes(counters: Counters, width: Width, cb: u32) -> Option<Vec<u8>> {
    let mut length = None;
    for version in versions(width) {
        if u32::try_from(version).is_ok_and(|version| version <= cb) {
            length = Some(version);
        }
    }
    let length = length?;
    // 作業セット・頁ファイル・その最大・専有・専有の作業セットは、ページを全て使っているものとして同じ量。
    let sizes = [counters.peak_working, counters.working, 0, 0, 0, 0, counters.working, counters.peak_working, counters.working, counters.working];
    let mut out = Vec::new();
    out.extend_from_slice(&u32::clamped(length).to_le_bytes());
    out.extend_from_slice(&counters.faults.to_le_bytes());
    for size in sizes {
        match width {
            Width::Four => out.extend_from_slice(&u32::clamped(size).to_le_bytes()),
            Width::Eight => out.extend_from_slice(&size.to_le_bytes()),
        }
    }
    out.resize(length, 0);
    Some(out)
}
