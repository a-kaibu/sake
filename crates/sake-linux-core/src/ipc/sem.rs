//! System V のセマフォの組 (`semget`・`semop`・`semctl`)。

use crate::errno::Errno;
use crate::ipc::record::take;

mod control;
mod queues;
#[cfg(test)]
mod tests;

pub use self::control::{Command, Member, size, state};
pub use self::queues::{Actor, Applied, Operating, Queues};

/// 組の数の上限 (`SEMMNI`)。
pub const MOST_SETS: u32 = 32_000;
/// 組一つのセマフォの数の上限 (`SEMMSL`)。
pub const MOST_IN_SET: u32 = 32_000;
/// 全てのセマフォの数の上限 (`SEMMNS`)。
pub const MOST_SEMAPHORES: u32 = 1_024_000_000;
/// 一度の操作の数の上限 (`SEMOPM`)。
pub const MOST_OPERATIONS: usize = 500;
/// 値の上限 (`SEMVMX`)。戻し方の大きさの上限 (`SEMAEM`) も同じ。
pub const LARGEST: u16 = 32_767;
/// 待たない (`IPC_NOWAIT`)。
const NOWAIT: u16 = 0o4000;
/// 終わるときに戻す (`SEM_UNDO`)。
const UNDO: u16 = 0o10000;

/// セマフォ一つ。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Semaphore {
    /// 値 (0 から [`LARGEST`])。
    pub value: u16,
    /// 最後に扱ったプロセス。
    pub process: u32,
}

/// 組一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Set {
    /// セマフォ。
    pub semaphores: Vec<Semaphore>,
    /// 最後に操作した時刻 (秒)。
    pub operated: u64,
    /// 作ったか値か設定を替えた時刻。
    pub changed: u64,
}

/// 操作一つ (`struct sembuf`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Operation {
    /// 組の中の番号。
    pub number: u16,
    /// 足す値。0 は値が 0 になるのを待つ。
    pub change: i16,
    /// 旗。
    pub flags: u16,
}

impl Operation {
    /// `struct sembuf` の 6 バイト。
    ///
    /// # 契約
    /// - 拒む: 短ければ EFAULT
    /// - 後: 番号、足す値、旗の順 @test(sake-linux-core ipc::sem::tests::operations_apply_all_or_nothing)
    pub fn read(record: &[u8]) -> Result<Operation, Errno> {
        Ok(Operation { number: u16::from_le_bytes(take(record, 0)?), change: i16::from_le_bytes(take(record, 2)?), flags: u16::from_le_bytes(take(record, 4)?) })
    }

    /// 値を替える操作があるか。権限は、あれば書き、無ければ読みが要る。
    #[must_use]
    pub const fn alters(self) -> bool {
        self.change != 0
    }

    /// 終わるときに戻す量の増える分。`SEM_UNDO` が無ければ 0。
    #[must_use]
    pub fn undone(self) -> i32 {
        if self.flags & UNDO == 0 { 0 } else { i32::from(self.change).saturating_neg() }
    }
}

/// 操作の並びを試した結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tried {
    /// 全て進めた後の値。
    Done(Vec<Semaphore>),
    /// この番目の操作で待つ。
    Blocked(Operation),
}

impl Set {
    /// `count` 個のセマフォの、時刻 `now` に作った組。
    #[must_use]
    pub fn new(count: usize, now: u64) -> Set {
        Set { semaphores: vec![Semaphore::default(); count], operated: 0, changed: now }
    }

    /// `operations` を順に試す。値は変えない。
    ///
    /// # 契約
    /// - 前: 番号は組の中 @caller
    /// - 拒む: 値が上限を超えれば ERANGE、進めない操作が `IPC_NOWAIT` なら EAGAIN
    /// - 後: 全て進めた値か、進めない初めの操作 @test(sake-linux-core ipc::sem::tests::operations_apply_all_or_nothing)
    pub fn tried(&self, operations: &[Operation], process: u32) -> Result<Tried, Errno> {
        let mut values = self.semaphores.clone();
        for &operation in operations {
            let semaphore = values.get_mut(usize::from(operation.number)).ok_or(Errno::TooLarge)?;
            let next = i32::from(semaphore.value).saturating_add(operation.change.into());
            if next < 0 || operation.change == 0 && next != 0 {
                return if operation.flags & NOWAIT == 0 { Ok(Tried::Blocked(operation)) } else { Err(Errno::Again) };
            }
            semaphore.value = u16::try_from(next).ok().filter(|&value| value <= LARGEST).ok_or(Errno::Range)?;
            semaphore.process = process;
        }
        Ok(Tried::Done(values))
    }
}
