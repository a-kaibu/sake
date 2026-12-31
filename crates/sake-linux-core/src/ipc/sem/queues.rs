//! 全ての組と、待っている操作と、終わるときに戻す量。値が変わるたびに、待っている操作を先から進める。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;

use super::{LARGEST, MOST_IN_SET, MOST_SEMAPHORES, Operation, Set, Tried};
use crate::errno::Errno;
use crate::ipc::{Credentials, Found, Get, PRIVATE, Table, Want};

#[cfg(test)]
mod tests;

/// 呼んだスレッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Actor {
    /// スレッドの番号。
    pub thread: u32,
    /// プロセスの番号。
    pub process: u32,
    /// 実効の利用者とグループ。
    pub caller: Credentials,
    /// 今の時刻 (秒)。
    pub time: u64,
}

/// `semop` の呼び出し。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Operating {
    /// 組の番号。
    pub set: u32,
    /// 操作。
    pub operations: Vec<Operation>,
}

/// 操作した結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Applied {
    /// 進めた。
    Done,
    /// 進めるまで待つ。
    Waits,
}

/// 待っている操作。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Waiting {
    pub(super) thread: u32,
    process: u32,
    pub(super) operating: Operating,
}

/// 全ての組。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Queues {
    pub(super) table: Table<Set>,
    /// 待っている操作 (待ち始めた順)。
    pub(super) waiting: Vec<Waiting>,
    /// 待っていた呼び出しへの答え。
    handed: BTreeMap<u32, Result<(), Errno>>,
    /// プロセスと組ごとの、終わるときに足す量 (組の中の番号ごと)。
    pub(super) undo: BTreeMap<(u32, u32), BTreeMap<u16, i32>>,
}

impl Queues {
    /// `semget`。
    ///
    /// # 契約
    /// - 拒む: 数が上限を超えるか、作るのに 0 か、在る組より多ければ EINVAL、全体の数が上限を超えれば ENOSPC、他は [`Table::find`] の通り
    /// - 後: 組の番号 @test(sake-linux-core ipc::sem::queues::tests::waiting_operations_go_in_order)
    pub fn open(&mut self, get: Get, count: u32, caller: Credentials, now: u64) -> Result<u32, Errno> {
        if count > MOST_IN_SET {
            return Err(Errno::Invalid);
        }
        let count = sake_num::host_len(count);
        if get.key != PRIVATE && self.table.named(get.key).is_some_and(|entry| count > entry.object.semaphores.len()) && !get.exclusive() {
            return Err(Errno::Invalid);
        }
        match self.table.find(get, caller)? {
            Found::Old(id) => Ok(id),
            Found::New => {
                if count == 0 {
                    return Err(Errno::Invalid);
                }
                let held = self.table.iter().fold(0_usize, |held, entry| held.saturating_add(entry.object.semaphores.len()));
                if held.saturating_add(count) > sake_num::host_len(MOST_SEMAPHORES) {
                    return Err(Errno::NoSpace);
                }
                self.table.insert(get, caller, Set::new(count, now))
            }
        }
    }

    /// `semop`・`semtimedop`。`Waits` の呼び出しは、[`Queues::answered`] に答えが来るまで待つ。
    ///
    /// # 契約
    /// - 拒む: 無い組は EINVAL、組に無い番号は EFBIG、権限が足りなければ EACCES、他は [`Set::tried`] の通り
    /// - 後: 全て進めたか、待ちの列の末尾に居る @test(sake-linux-core ipc::sem::queues::tests::waiting_operations_go_in_order)
    pub fn operate(&mut self, operating: Operating, by: Actor) -> Result<Applied, Errno> {
        let entry = self.table.get(operating.set)?;
        let mut alters = false;
        for operation in &operating.operations {
            if usize::from(operation.number) >= entry.object.semaphores.len() {
                return Err(Errno::TooLarge);
            }
            alters |= operation.alters();
        }
        entry.permission.check(by.caller, if alters { Want::Write } else { Want::Read })?;
        let waiting = Waiting { thread: by.thread, process: by.process, operating };
        if self.attempt(&waiting, by.time)? {
            self.settle(waiting.operating.set, by.time);
            Ok(Applied::Done)
        } else {
            self.waiting.push(waiting);
            Ok(Applied::Waits)
        }
    }

    /// 待っていた呼び出しの答え。まだなら `None`。
    ///
    /// # 契約
    /// - 後: 答えは一度だけ @test(sake-linux-core ipc::sem::queues::tests::waiting_operations_go_in_order)
    pub fn answered(&mut self, thread: u32) -> Option<Result<(), Errno>> {
        self.handed.remove(&thread)
    }

    /// `waiting` の操作が全て進めれば進める。進めなければ偽。
    fn attempt(&mut self, waiting: &Waiting, now: u64) -> Result<bool, Errno> {
        let Operating { set, ref operations } = waiting.operating;
        let entry = self.table.get_mut(set)?;
        let Tried::Done(values) = entry.object.tried(operations, waiting.process)? else { return Ok(false) };
        // (戻す量が上限を超える操作は、値も変えない)
        let mut adjusted = self.undo.get(&(waiting.process, set)).cloned().absent(Absent::NotFound, BTreeMap::new());
        let mut undone = false;
        for operation in operations {
            if operation.undone() != 0 {
                let held = adjusted.entry(operation.number).or_insert(0);
                *held = held.saturating_add(operation.undone());
                if held.unsigned_abs() > u32::from(LARGEST) {
                    return Err(Errno::Range);
                }
                undone = true;
            }
        }
        entry.object.semaphores = values;
        entry.object.operated = now;
        if undone {
            self.undo.insert((waiting.process, set), adjusted);
        }
        Ok(true)
    }

    /// 組 `set` の待っている操作を、進めるものが無くなるまで先から進める。
    pub(super) fn settle(&mut self, set: u32, now: u64) {
        let mut at = 0;
        while let Some(waiting) = self.waiting.get(at) {
            if waiting.operating.set != set {
                at = at.saturating_add(1);
                continue;
            }
            let waiting = waiting.clone();
            match self.attempt(&waiting, now) {
                Ok(false) => at = at.saturating_add(1),
                Ok(true) => {
                    self.waiting.remove(at);
                    self.handed.insert(waiting.thread, Ok(()));
                    at = 0;
                }
                Err(errno) => {
                    self.waiting.remove(at);
                    self.handed.insert(waiting.thread, Err(errno));
                }
            }
        }
    }

    /// 組 `id` を消す。
    ///
    /// # 契約
    /// - 拒む: 無ければ EINVAL、持ち主でも特権でもなければ EPERM
    /// - 後: 待っていた呼び出しは EIDRM、戻す量は無い @test(sake-linux-core ipc::sem::queues::tests::removed_sets_answer_their_waiters)
    pub fn remove(&mut self, id: u32, caller: Credentials) -> Result<(), Errno> {
        self.table.get(id)?.permission.governs(caller)?;
        self.table.remove(id)?;
        for waiting in &self.waiting {
            if waiting.operating.set == id {
                self.handed.insert(waiting.thread, Err(Errno::Removed));
            }
        }
        self.waiting.retain(|waiting| waiting.operating.set != id);
        self.undo.retain(|&(_, set), _| set != id);
        Ok(())
    }

    /// スレッド `thread` は、もう待たない。
    ///
    /// # 契約
    /// - 後: 待ちの列にも、渡すものにも無い @test(sake-linux-core ipc::sem::queues::tests::removed_sets_answer_their_waiters)
    pub fn forget(&mut self, thread: u32) {
        self.handed.remove(&thread);
        self.waiting.retain(|waiting| waiting.thread != thread);
    }

    /// プロセス `process` が終わったので、戻す量を足す。値は 0 と上限の間に収める。
    ///
    /// # 契約
    /// - 後: 戻す量は無くなり、進めるようになった操作は進む @test(sake-linux-core ipc::sem::queues::tests::exits_give_back_what_was_taken)
    pub fn exit(&mut self, process: u32, now: u64) {
        let mut sets = Vec::new();
        for &(holder, set) in self.undo.keys() {
            if holder == process {
                sets.push(set);
            }
        }
        for set in sets {
            let Some(adjusted) = self.undo.remove(&(process, set)) else { continue };
            let Ok(entry) = self.table.get_mut(set) else { continue };
            for (number, amount) in adjusted {
                if let Some(semaphore) = entry.object.semaphores.get_mut(usize::from(number)) {
                    let next = i32::from(semaphore.value).saturating_add(amount).clamp(0, LARGEST.into());
                    semaphore.value = sake_num::low_half(next.unsigned_abs());
                    semaphore.process = process;
                }
            }
            entry.object.operated = now;
            self.settle(set, now);
        }
    }
}
