//! 実 CPU のプロセスに置くメモリの場所。

use super::*;

/// 子の決まった番地に置く頁の並び。
#[derive(Clone, Copy, Debug)]
pub struct Map {
    /// 最初の番地。
    pub at: u64,
    /// バイト数 (頁の倍数)。
    pub len: usize,
    /// 子が書けるか。
    pub write: bool,
    /// 子が命令として実行できるか。
    pub execute: bool,
}

impl Map {
    /// `addr` がこの並びの中なら、先頭からの距離。
    #[must_use]
    pub fn offset(&self, addr: u64) -> Option<usize> {
        usize::try_from(addr.checked_sub(self.at)?).ok().filter(|at| *at < self.len)
    }
}

/// 命令を置く頁。
pub const CODE: Map = Map { at: 0x5000_0000, len: PAGE, write: false, execute: true };

/// 読み書きする頁。
pub const DATA: Map = Map { at: 0x6000_0000, len: 4 * PAGE, write: true, execute: false };

/// 読むだけの頁 ([`DATA`] のすぐ後。その後には頁が無い)。
pub const FROZEN: Map = Map { at: 0x6000_4000, len: PAGE, write: false, execute: false };

/// 全ての並び。
pub const MAPS: [Map; 3] = [CODE, DATA, FROZEN];

/// `/proc/<pid>/maps` の中身から、[`MAPS`] の外の範囲。スタックは触れられると下へ伸びるので、伸びうる所も含める。
pub(super) fn own_ranges(maps: &str) -> Vec<Range<u64>> {
    /// スタックが伸びうる大きさ (`ulimit -s` の既定の 8 MiB と、その手前の隙間)。
    const GROWS: u64 = 16 << 20;
    let mut own = Vec::new();
    for line in maps.lines() {
        let (range, rest) = line.split_once(' ').unwrap();
        let (start, end) = range.split_once('-').unwrap();
        let [start, end] = [start, end].map(|at| u64::from_str_radix(at, 16).unwrap());
        if start >= LOW as u64 {
            own.push(if rest.ends_with("[stack]") { start - GROWS..end } else { start..end });
        }
    }
    own
}

/// 共有の頁を作る。
pub(super) fn shared(len: usize) -> NonNull<u8> {
    // SAFETY: 新しい無名のマッピングを求めるだけで、既存のメモリには触れない。
    let page = unsafe { libc::mmap(std::ptr::null_mut(), len, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED | libc::MAP_ANONYMOUS, -1, 0) };
    assert_ne!(page, libc::MAP_FAILED, "mmap に失敗した");
    NonNull::new(page.cast()).expect("mmap は null を返さない")
}
