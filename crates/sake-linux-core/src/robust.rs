//! robust futex の並び: スレッドがメモリを手放すときに、持ったままの鍵を持ち主が終わったと印し、待ち手を起こす (`set_robust_list`)。

use crate::errno::Errno;
use crate::pidns::Shown;

/// 語の、持ち主のスレッドの番号の欄 (FUTEX_TID_MASK)。
const OWNER: u32 = 0x3FFF_FFFF;
/// 語の、持ち主が終わった印 (FUTEX_OWNER_DIED)。
const DIED: u32 = 0x4000_0000;
/// 語の、待ち手の居る印 (FUTEX_WAITERS)。
const WAITERS: u32 = 0x8000_0000;
/// たどる要素の数の上限 (ROBUST_LIST_LIMIT)。
const LIMIT: u32 = 2048;

/// 語に持ち主として書くスレッドの番号。ゲストが `gettid` で知る、そのスレッドの名前空間での番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Owner(pub Shown);

/// ゲストの `long` とポインタの幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    /// 32 ビット。
    Narrow,
    /// 64 ビット。
    Long,
}

impl Width {
    /// バイト数。
    const fn bytes(self) -> u64 {
        match self {
            Width::Narrow => 4,
            Width::Long => 8,
        }
    }
}

/// 並びを置くメモリ。番地と幅は持つ側のもの。
pub trait Memory {
    /// `at` のポインタ (`long`) 一つ。読めなければ `None`。
    fn pointer(&mut self, at: u64) -> Option<u64>;
    /// `at` の 4 バイトの語。読めなければ `None`。
    fn word(&mut self, at: u64) -> Option<u32>;
    /// `at` の 4 バイトの語を `value` にする。書けなければ偽。
    fn store(&mut self, at: u64, value: u32) -> bool;
    /// `at` の語を共有の鍵で待つ一人を起こす。
    fn wake(&mut self, at: u64);
}

/// 並びの要素の語の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Death {
    /// 何もしない。
    Leave,
    /// 語はそのままで、待ち手を一人起こす。
    Wake,
    /// 語を `value` にして、`wakes` なら待ち手を一人起こす。
    Mark {
        /// 新しい語。
        value: u32,
        /// 待ち手を起こすか。
        wakes: bool,
    },
}

/// 要素の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Held {
    /// 優先度を継ぐ鍵 (要素のポインタの下の 1 ビット)。
    pub inherits: bool,
    /// 取っている途中か放している途中の要素 (`list_op_pending`)。
    pub pending: bool,
}

/// 語 `value` の要素を、スレッド `owner` が手放すときの扱い。
///
/// # 契約
/// - 後: 持ち主が `owner` の語は、待ち手の印を残して持ち主が終わった印にする。待ち手が居て優先度を継がなければ起こす。途中の要素の持ち主の居ない語は、待ち手を起こすだけ @test(sake-linux-core robust::tests::only_the_owned_words_are_marked)
#[must_use]
pub const fn death(value: u32, owner: Owner, held: Held) -> Death {
    let holder = value & OWNER;
    // (放した直後で、待ち手を起こす前に終わったスレッドの代わりに起こす)
    if held.pending && !held.inherits && holder == 0 {
        return Death::Wake;
    }
    if holder != owner.0.number() {
        return Death::Leave;
    }
    Death::Mark { value: value & WAITERS | DIED, wakes: !held.inherits && value & WAITERS != 0 }
}

/// 要素のポインタを、番地と優先度を継ぐかに分ける。
const fn split(pointer: u64) -> (u64, bool) {
    (pointer & !1, pointer & 1 != 0)
}

/// `at` の要素の語を扱う。扱えなければ (揃っていないか、読み書きできない) 偽。
fn handle<M: Memory>(memory: &mut M, at: u64, owner: Owner, held: Held) -> bool {
    if !at.is_multiple_of(4) {
        return false;
    }
    let Some(value) = memory.word(at) else { return false };
    match death(value, owner, held) {
        Death::Leave => {}
        Death::Wake => memory.wake(at),
        Death::Mark { value, wakes } => {
            if !memory.store(at, value) {
                return false;
            }
            if wakes {
                memory.wake(at);
            }
        }
    }
    true
}

/// 幅 `width` の番地の足し算。`offset` は符号付きの `long`。
const fn shifted(width: Width, entry: u64, offset: u64) -> u64 {
    let sum = entry.wrapping_add(offset);
    match width {
        Width::Narrow => sum & 0xFFFF_FFFF,
        Width::Long => sum,
    }
}

/// `head` の並びを持つスレッド `owner` が、メモリを手放す。
///
/// 並びの頭は三つの `long`: 最初の要素、要素から語までの隔たり、途中の要素。
///
/// # 契約
/// - 後: 頭へ戻るまでの要素 (多くて 2048) と途中の要素の語を [`death`] の通りにする。読めない所と扱えない語でやめる @test(sake-linux-core robust::tests::the_list_is_walked_to_the_head) @test(handlers_run_like_linux)
pub fn release<M: Memory>(memory: &mut M, width: Width, head: u64, owner: Owner) {
    let Some(first) = memory.pointer(head) else { return };
    let Some(offset) = memory.pointer(shifted(width, head, width.bytes())) else { return };
    let Some(pending) = memory.pointer(shifted(width, head, width.bytes().wrapping_mul(2))) else { return };
    let (mut entry, mut inherits) = split(first);
    let (waiting, waiting_inherits) = split(pending);
    let mut left = LIMIT;
    while entry != head && left > 0 {
        // (次の要素は、語を扱う前に読む)
        let next = memory.pointer(entry);
        if entry != waiting && !handle(memory, shifted(width, entry, offset), owner, Held { inherits, pending: false }) {
            return;
        }
        let Some(next) = next else { return };
        (entry, inherits) = split(next);
        left = left.saturating_sub(1);
    }
    if waiting != 0 {
        handle(memory, shifted(width, waiting, offset), owner, Held { inherits: waiting_inherits, pending: true });
    }
}

/// `set_robust_list` の長さ `length` を確かめる。
///
/// # 契約
/// - 拒む: 三つの `long` の大きさでなければ EINVAL
/// - 後: 受け付ける @test(sake-linux-core robust::tests::the_head_has_three_longs)
pub const fn head(width: Width, length: u64) -> Result<(), Errno> {
    if length == width.bytes().wrapping_mul(3) { Ok(()) } else { Err(Errno::Invalid) }
}

#[cfg(test)]
mod tests;
