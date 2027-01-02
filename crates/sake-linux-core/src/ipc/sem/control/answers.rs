//! `semctl` の、組を読み書きする命令。

use sake_num::low_word;

use super::{Command, Member, state};
use crate::errno::Errno;
use crate::pidns;
use crate::userns::View;
use crate::ipc::sem::queues::{Actor, Queues, Waiting};
use crate::ipc::sem::{LARGEST, MOST_IN_SET, MOST_OPERATIONS, MOST_SEMAPHORES, MOST_SETS, Semaphore, Tried};
use crate::ipc::record::put;
use crate::ipc::{Caller, Ownership, Want};

impl Queues {
    /// `command` の指す組の様子と、呼び出しの答え。`Stat` は番号、他は場所。
    ///
    /// # 契約
    /// - 拒む: 無ければ EINVAL、`AnyByPlace` の他は読めなければ EACCES
    /// - 後: `Stat` は 0、場所で引けば番号と、構造体 @test(sake-linux-core ipc::sem::control::tests::commands_follow_the_way)
    pub fn described(&self, id: u32, command: Command, caller: Caller, reader: View) -> Result<(u32, Vec<u8>), Errno> {
        let (answer, entry, layout) = match command {
            Command::Stat(layout) => (0, self.table.get(id)?, layout),
            Command::ByPlace(layout) | Command::AnyByPlace(layout) => {
                let (found, entry) = self.table.at(id)?;
                (found, entry, layout)
            }
            Command::Remove | Command::Set(_) | Command::Limits | Command::Usage | Command::Process | Command::Value | Command::Values | Command::Waiting | Command::WaitingZero | Command::Assign | Command::AssignAll => return Err(Errno::Invalid),
        };
        if !matches!(command, Command::AnyByPlace(_)) {
            entry.permission.check(caller, Want::Read)?;
        }
        Ok((answer, state(layout, entry, reader)))
    }

    /// `IPC_SET`。
    ///
    /// # 契約
    /// - 拒む: 無ければ EINVAL、持ち主でも特権でもなければ EPERM、無い利用者は EINVAL
    /// - 後: 持ち主と権限を替える @test(sake-linux-core ipc::sem::control::tests::commands_follow_the_way)
    pub fn configure(&mut self, id: u32, ownership: Ownership, caller: Caller, reader: View, now: u64) -> Result<(), Errno> {
        let entry = self.table.get_mut(id)?;
        entry.permission.governs(caller)?;
        entry.permission.hand_over(ownership, reader)?;
        entry.object.changed = now;
        Ok(())
    }

    /// `GETVAL`・`GETPID`・`GETNCNT`・`GETZCNT` の答え。
    ///
    /// # 契約
    /// - 拒む: 無い組と番号は EINVAL、読めなければ EACCES
    /// - 後: 値、最後のプロセス、増えるのを待つ数か 0 を待つ数 @test(sake-linux-core ipc::sem::control::tests::waiters_are_counted_where_they_block)
    pub fn one(&self, Member { set: id, number }: Member, command: Command, caller: Caller, pids: pidns::View<'_>) -> Result<u32, Errno> {
        let entry = self.table.get(id)?;
        entry.permission.check(caller, Want::Read)?;
        let semaphore = entry.object.semaphores.get(sake_num::host_len(number)).ok_or(Errno::Invalid)?;
        Ok(match command {
            Command::Value => semaphore.value.into(),
            Command::Process => pids.shown(semaphore.process).number(),
            Command::Waiting => self.blocked(id, number, false),
            Command::WaitingZero => self.blocked(id, number, true),
            Command::Remove | Command::Set(_) | Command::Stat(_) | Command::ByPlace(_) | Command::AnyByPlace(_) | Command::Limits | Command::Usage | Command::Values | Command::Assign | Command::AssignAll => return Err(Errno::Invalid),
        })
    }

    /// 組 `id` の番号 `number` で止まっている操作の数。`zero` は 0 を待つもの。
    fn blocked(&self, id: u32, number: u32, zero: bool) -> u32 {
        let Ok(entry) = self.table.get(id) else { return 0 };
        let mut count = 0_u32;
        for Waiting { operating, .. } in &self.waiting {
            if operating.set != id {
                continue;
            }
            if let Ok(Tried::Blocked(operation)) = entry.object.tried(&operating.operations, 0)
                && u32::from(operation.number) == number
                && (operation.change == 0) == zero
            {
                count = count.saturating_add(1);
            }
        }
        count
    }

    /// `SETVAL`。
    ///
    /// # 契約
    /// - 拒む: 値が範囲の外なら ERANGE、無い組と番号は EINVAL、書けなければ EACCES
    /// - 後: 値を置き、その番号の戻す量は無くなり、進めるようになった操作は進む @test(sake-linux-core ipc::sem::control::tests::waiters_are_counted_where_they_block)
    pub fn assign(&mut self, Member { set: id, number }: Member, value: i32, by: Actor) -> Result<(), Errno> {
        let value = u16::try_from(value).ok().filter(|&value| value <= LARGEST).ok_or(Errno::Range)?;
        let entry = self.table.get_mut(id)?;
        let semaphore = entry.object.semaphores.get_mut(sake_num::host_len(number)).ok_or(Errno::Invalid)?;
        entry.permission.check(by.caller, Want::Write)?;
        *semaphore = Semaphore { value, process: by.process };
        entry.object.changed = by.time;
        for (&(_, set), adjusted) in &mut self.undo {
            if set == id
                && let Ok(number) = u16::try_from(number)
            {
                adjusted.remove(&number);
            }
        }
        self.settle(id, by.time);
        Ok(())
    }

    /// 組 `id` のセマフォの数を、読み書きの権限を確かめて返す。
    ///
    /// # 契約
    /// - 拒む: 無ければ EINVAL、権限が足りなければ EACCES
    /// - 後: 数 @test(sake-linux-core ipc::sem::control::tests::commands_follow_the_way)
    pub fn count(&self, id: u32, want: Want, caller: Caller) -> Result<usize, Errno> {
        let entry = self.table.get(id)?;
        entry.permission.check(caller, want)?;
        Ok(entry.object.semaphores.len())
    }

    /// `GETALL` の値の並び (16 ビットずつ)。
    ///
    /// # 契約
    /// - 拒む: 無ければ EINVAL、読めなければ EACCES
    /// - 後: 全ての値 @test(sake-linux-core ipc::sem::control::tests::waiters_are_counted_where_they_block)
    pub fn values(&self, id: u32, caller: Caller) -> Result<Vec<u8>, Errno> {
        let entry = self.table.get(id)?;
        entry.permission.check(caller, Want::Read)?;
        let mut record = Vec::new();
        for semaphore in &entry.object.semaphores {
            record.extend_from_slice(&semaphore.value.to_le_bytes());
        }
        Ok(record)
    }

    /// `SETALL`。`record` は 16 ビットの値の並び。
    ///
    /// # 契約
    /// - 前: 長さは [`Queues::count`] の 2 倍 @caller
    /// - 拒む: 値が上限を超えれば ERANGE (何も変えない)
    /// - 後: 全ての値を置き、組の戻す量は無くなり、進めるようになった操作は進む @test(sake-linux-core ipc::sem::control::tests::waiters_are_counted_where_they_block)
    pub fn assign_all(&mut self, id: u32, record: &[u8], by: Actor) -> Result<(), Errno> {
        let entry = self.table.get_mut(id)?;
        entry.permission.check(by.caller, Want::Write)?;
        let (values, _) = record.as_chunks::<2>();
        let mut semaphores = entry.object.semaphores.clone();
        for (semaphore, bytes) in semaphores.iter_mut().zip(values) {
            let value = u16::from_le_bytes(*bytes);
            if value > LARGEST {
                return Err(Errno::Range);
            }
            *semaphore = Semaphore { value, process: by.process };
        }
        entry.object.semaphores = semaphores;
        entry.object.changed = by.time;
        self.undo.retain(|&(_, set), _| set != id);
        self.settle(id, by.time);
        Ok(())
    }

    /// `IPC_INFO` と `SEM_INFO` の `seminfo` と、答え (使っている一番後ろの場所)。
    ///
    /// # 契約
    /// - 後: `SEM_INFO` は、大きさと戻す量の上限の代わりに、組の数とセマフォの数 @test(sake-linux-core ipc::sem::control::tests::commands_follow_the_way)
    #[must_use]
    pub fn limits(&self, usage: bool) -> (u32, [u8; 40]) {
        let (mut size, mut adjust) = (20, u32::from(LARGEST));
        if usage {
            let mut semaphores = 0_u64;
            for entry in self.table.iter() {
                semaphores = semaphores.saturating_add(sake_num::len64(entry.object.semaphores.len()));
            }
            size = low_word(sake_num::len64(self.table.len()));
            adjust = low_word(semaphores);
        }
        let operations = low_word(sake_num::len64(MOST_OPERATIONS));
        let values = [MOST_SEMAPHORES, MOST_SETS, MOST_SEMAPHORES, MOST_SEMAPHORES, MOST_IN_SET, operations, operations, size, u32::from(LARGEST), adjust];
        let mut record = [0; 40];
        for (at, value) in (0..).step_by(4).zip(values) {
            put(&mut record, at, &value.to_le_bytes());
        }
        (self.table.highest(), record)
    }
}
