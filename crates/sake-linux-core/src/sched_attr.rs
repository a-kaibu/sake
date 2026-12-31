//! `sched_getattr`・`sched_setattr` の `struct sched_attr` の形と判断 (Linux 6.8 の kernel/sched/syscalls.c)。順番の決め方は
//! `SCHED_NORMAL` だけで、値は nice 値。

use sake_num::{Absent, OrAbsent as _};

use crate::errno::Errno;
use crate::priority::{Holder, Niceness};

/// 構造体の大きさ (`SCHED_ATTR_SIZE_VER1`)。
pub const SIZE: usize = 56;
/// [`SIZE`] の、大きさの欄に書くバイト列。
pub const SIZE_FIELD: [u8; 4] = 56_u32.to_le_bytes();
/// 一番小さい大きさ (`SCHED_ATTR_SIZE_VER0`)。
pub const FIRST_SIZE: usize = 48;
/// 受ける大きさの上限 (1 ページ)。
pub const LARGEST_SIZE: usize = 4096;
/// `uclamp` の上の端の既定 (`SCHED_CAPACITY_SCALE`)。
const CAPACITY: u32 = 1024;
/// `SCHED_DEADLINE`。
const DEADLINE: u32 = 6;
/// `SCHED_FIFO`。
const FIFO: u32 = 1;
/// `SCHED_RR`。
const ROUND_ROBIN: u32 = 2;
/// `valid_policy` の受ける値 (NORMAL, FIFO, RR, BATCH, IDLE, DEADLINE)。
const POLICIES: [u32; 6] = [0, FIFO, ROUND_ROBIN, 3, 5, DEADLINE];
/// `SCHED_FLAG_KEEP_POLICY`。
const KEEP_POLICY: u64 = 0x08;
/// `SCHED_FLAG_UTIL_CLAMP_MIN` と `_MAX`。
const CLAMPS: u64 = 0x60;
/// `SCHED_FLAG_ALL | SCHED_FLAG_SUGOV`。
const FLAGS: u64 = 0x1000_007f;
/// `SCHED_DEADLINE` の実行時間の下限 (1 << DL_SCALE)。
const SHORTEST: u64 = 1024;
/// 実時間の優先度の上限。
const HIGHEST_PRIORITY: u32 = 99;

/// `struct sched_attr` の欄の位置。
mod offset {
    pub(super) const POLICY: usize = 4;
    pub(super) const FLAGS: usize = 8;
    pub(super) const NICE: usize = 16;
    pub(super) const PRIORITY: usize = 20;
    pub(super) const RUNTIME: usize = 24;
    pub(super) const DEADLINE: usize = 32;
    pub(super) const PERIOD: usize = 40;
    pub(super) const LARGEST_CLAMP: usize = 52;
}

fn word(bytes: &[u8], at: usize) -> u32 {
    bytes.get(at..).and_then(<[u8]>::first_chunk).map(|held| u32::from_le_bytes(*held)).absent(Absent::PastEnd, 0)
}

fn long(bytes: &[u8], at: usize) -> u64 {
    bytes.get(at..).and_then(<[u8]>::first_chunk).map(|held| u64::from_le_bytes(*held)).absent(Absent::PastEnd, 0)
}

fn put(bytes: &mut [u8], at: usize, value: &[u8]) {
    for (held, byte) in bytes.iter_mut().skip(at).zip(value) {
        *held = *byte;
    }
}

/// `sched_getattr` の長さ `length` の引数を確かめて、書く長さを返す。
///
/// # 契約
/// - 拒む: 番地が 0、番号が負、長さが 48 より短いか 1 ページより長い、旗がある、なら EINVAL
/// - 後: 長さと 56 の小さい方 @test(sake-linux-core sched_attr::tests::lengths_are_bounded)
pub fn reading(Reading { process, at, length, flags }: Reading) -> Result<usize, Errno> {
    let length = usize::try_from(length).map_err(|_| Errno::Invalid)?;
    if at == 0 || process.cast_signed() < 0 || !(FIRST_SIZE..=LARGEST_SIZE).contains(&length) || flags != 0 {
        return Err(Errno::Invalid);
    }
    Ok(length.min(SIZE))
}

/// `sched_getattr` の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    /// 相手の番号。0 は呼んだスレッド。
    pub process: u32,
    /// 書く番地。
    pub at: u64,
    /// 場所の長さ。
    pub length: u32,
    /// 旗。
    pub flags: u32,
}

/// nice 値 `niceness` のスレッドの `struct sched_attr`。`length` は書く長さで、大きさの欄に入る。
///
/// # 契約
/// - 後: 大きさ、`SCHED_NORMAL`、nice 値、`uclamp` の端 (0 と 1024)。他は 0 @test(sake-linux-core sched_attr::tests::what_is_read_is_accepted_again)
#[must_use]
pub fn reported(niceness: Niceness, length: usize) -> [u8; SIZE] {
    let mut bytes = [0; SIZE];
    // (56 以下は下の 8 ビットに収まる)
    let [size, ..] = length.min(SIZE).to_le_bytes();
    put(&mut bytes, 0, &[size]);
    put(&mut bytes, offset::NICE, &i32::from(niceness.value()).to_le_bytes());
    put(&mut bytes, offset::LARGEST_CLAMP, &CAPACITY.to_le_bytes());
    bytes
}

/// `sched_setattr` で先頭の大きさの欄 `size` から読む長さ。
///
/// # 契約
/// - 拒む: 48 より短いか 1 ページより長い大きさは E2BIG (0 は 48)
/// - 後: 読む長さ @test(sake-linux-core sched_attr::tests::lengths_are_bounded)
pub fn declared(size: u32) -> Result<usize, Errno> {
    let size = if size == 0 { FIRST_SIZE } else { usize::try_from(size).map_err(|_| Errno::ArgumentsTooLong)? };
    if (FIRST_SIZE..=LARGEST_SIZE).contains(&size) { Ok(size) } else { Err(Errno::ArgumentsTooLong) }
}

/// 読んだ `struct sched_attr`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attributes {
    policy: u32,
    flags: u64,
    niceness: Niceness,
    priority: u32,
    runtime: u64,
    deadline: u64,
    period: u64,
}

/// `sched_setattr` の断り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Declined {
    /// エラー番号を返す。
    Error(Errno),
    /// `SCHED_NORMAL` の他の順番の決め方か、旗。実行は扱わない使い方で止まる。
    Unhandled,
}

impl Attributes {
    /// [`declared`] の長さだけ読んだ `bytes` を解く。
    ///
    /// # 契約
    /// - 拒む: 56 より後に 0 でないバイトがあれば E2BIG、`uclamp` の旗があって 56 より短いか、順番の決め方が負なら EINVAL
    /// - 後: nice 値は -20 から 19 に収める @test(sake-linux-core sched_attr::tests::unknown_tails_are_refused)
    pub fn parsed(bytes: &[u8]) -> Result<Attributes, Errno> {
        if bytes.iter().skip(SIZE).any(|byte| *byte != 0) {
            return Err(Errno::ArgumentsTooLong);
        }
        let flags = long(bytes, offset::FLAGS);
        let policy = word(bytes, offset::POLICY);
        if (flags & CLAMPS != 0 && bytes.len() < SIZE) || policy.cast_signed() < 0 {
            return Err(Errno::Invalid);
        }
        Ok(Attributes {
            policy,
            flags,
            niceness: Niceness::clamped(word(bytes, offset::NICE).cast_signed()),
            priority: word(bytes, offset::PRIORITY),
            runtime: long(bytes, offset::RUNTIME),
            deadline: long(bytes, offset::DEADLINE),
            period: long(bytes, offset::PERIOD),
        })
    }

    /// `__checkparam_dl`: 実行時間、期限、周期の順に大きく、64 ビットの符号のビットを使わない。
    const fn timely(&self) -> bool {
        let period = if self.period == 0 { self.deadline } else { self.period };
        self.deadline != 0 && self.runtime >= SHORTEST && self.deadline >> 63 == 0 && period >> 63 == 0 && self.runtime <= self.deadline && self.deadline <= period
    }

    /// `holder` に付ける nice 値。
    ///
    /// # 契約
    /// - 拒む: 知らない順番の決め方か旗、決め方に合わない優先度は EINVAL。`SCHED_NORMAL` の他と旗は `Unhandled`。
    ///   特権の無い利用者が、他の利用者を指すか nice 値を下げるのは EPERM
    /// - 後: 付ける nice 値 @test(sake-linux-core sched_attr::tests::only_allowed_changes_are_made)
    pub fn niceness(&self, user: u32, holder: &Holder) -> Result<Niceness, Declined> {
        let invalid = Err(Declined::Error(Errno::Invalid));
        // (`SCHED_FLAG_KEEP_POLICY` は今の決め方を使う)
        let policy = if self.flags & KEEP_POLICY != 0 { 0 } else { self.policy };
        if !POLICIES.contains(&policy) || self.flags & !FLAGS != 0 || self.priority > HIGHEST_PRIORITY {
            return invalid;
        }
        if (policy == DEADLINE && !self.timely()) || (policy == FIFO || policy == ROUND_ROBIN) != (self.priority != 0) {
            return invalid;
        }
        if policy != 0 || self.flags != 0 {
            return Err(Declined::Unhandled);
        }
        if user != 0 && (user != holder.user || self.niceness < holder.niceness) {
            return Err(Declined::Error(Errno::NotPermitted));
        }
        Ok(self.niceness)
    }
}

#[cfg(test)]
mod tests;
