//! メモリの固定 (`mlock`・`mlock2`・`munlock`・`munlockall`) の引数と上限の規則 (mm/mlock.c)。

use core::ops::Range;

use crate::errno::Errno;
use crate::remap::Stretch;

/// 1 ページの大きさ。
const PAGE: u64 = 4096;
/// `mlock2` の旗: 内容は触れた時に置く (`MLOCK_ONFAULT`)。
const ON_FAULT: u32 = 1;

/// 固定した所の内容を、いつ置くか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Populate {
    /// 呼び出しの中で全て置く。
    Now,
    /// 触れた時に置く。
    OnFault,
}

/// `mlock2` の旗 `flags`。
///
/// # 契約
/// - 拒む: `MLOCK_ONFAULT` の他の旗があれば EINVAL
/// - 後: 旗の通りの置き方 @test(sake-linux-core memory_lock::tests::the_range_covers_every_touched_page)
pub const fn populate(flags: u32) -> Result<Populate, Errno> {
    match flags {
        0 => Ok(Populate::Now),
        ON_FAULT => Ok(Populate::OnFault),
        _ => Err(Errno::Invalid),
    }
}

/// 指した番地と長さに触れるページ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pages {
    /// 始まりの番地 (ページの境)。
    start: u64,
    /// ページの境に上げた長さ。
    length: u64,
}

impl Pages {
    /// 指した範囲に触れるページ。始まりはページの境に下げ、長さは上げる (長さは Linux と同じく回り込む)。
    #[must_use]
    pub const fn touching(Stretch { at, length }: Stretch) -> Pages {
        let inside = at & (PAGE - 1);
        Pages { start: at & !(PAGE - 1), length: length.wrapping_add(inside).wrapping_add(PAGE - 1) & !(PAGE - 1) }
    }

    /// 丸めた長さ。上限の勘定はこれで数える。
    #[must_use]
    pub const fn length(self) -> u64 {
        self.length
    }

    /// ページの範囲。長さが無ければ空。
    ///
    /// # 契約
    /// - 拒む: 番地の終わりを越えれば EINVAL
    /// - 後: 始まりから丸めた長さ @test(sake-linux-core memory_lock::tests::the_range_covers_every_touched_page)
    pub const fn range(self) -> Result<Range<u64>, Errno> {
        match self.start.checked_add(self.length) {
            Some(end) => Ok(self.start..end),
            None => Err(Errno::Invalid),
        }
    }
}

/// 固定してよい量 (`RLIMIT_MEMLOCK` の今の上限) と、特権。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Allowance {
    /// 今の上限 (バイト)。
    pub limit: u64,
    /// 上限を越えて固定できる (`CAP_IPC_LOCK`)。
    pub privileged: bool,
}

impl Allowance {
    /// 固定を頼めるか (`can_do_mlock`)。
    ///
    /// # 契約
    /// - 拒む: 特権が無く上限が 0 なら EPERM
    /// - 後: 他は許す @test(sake-linux-core memory_lock::tests::the_allowance_counts_whole_pages)
    pub const fn may_lock(self) -> Result<(), Errno> {
        if self.privileged || self.limit != 0 { Ok(()) } else { Err(Errno::NotPermitted) }
    }

    /// 固定した量が `total` バイトになってよいか。
    ///
    /// # 契約
    /// - 後: 特権があるか、ページの数が上限のページの数以下なら真 @test(sake-linux-core memory_lock::tests::the_allowance_counts_whole_pages)
    #[must_use]
    pub const fn holds(self, total: u64) -> bool {
        self.privileged || total / PAGE <= self.limit / PAGE
    }
}

#[cfg(test)]
mod tests;
