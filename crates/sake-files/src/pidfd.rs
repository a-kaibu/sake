//! プロセスを指す記述子 (Linux の pidfd)。相手が終わると読める。相手の生き死には OS の層が持ち、ここは終わったことだけを受ける。

use sake_net_core::local::Ready;
use sake_num::{Absent, OrAbsent as _};

use crate::interest::Side;
use crate::store::Store;
use crate::table::{Status, Table, Target};
use crate::{Answer, Failure, Files, Refusal};

/// 記述子の指す相手。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Watched {
    pub(crate) process: u32,
    pub(crate) ended: bool,
}

impl<S: Store> Files<S> {
    /// プロセス `process` を指す記述子を、空いている記述子に開く。`ended` は相手がもう終わっているか。
    ///
    /// # 契約
    /// - 拒む: 空いた記述子が無ければ `Refusal::TooManyOpen`
    /// - 後: 記述子。終わっていれば読める。exec で閉じる @test(a_process_descriptor_is_readable_after_the_end)
    pub fn process_open(&mut self, process: u32, ended: bool, status: Status) -> Answer<i32> {
        self.table.watched(Watched { process, ended }, status)
    }

    /// 記述子の指すプロセスの番号。
    ///
    /// # 契約
    /// - 拒む: 開いていないか、プロセスを指す記述子でなければ `Refusal::BadDescriptor`
    /// - 後: 開いたときの番号 @test(a_process_descriptor_is_readable_after_the_end)
    pub fn process_of(&self, fd: i32) -> Answer<u32> {
        match self.table.description(fd)?.target {
            Target::Process(id) => Ok(self.table.watched_processes.get(&id).ok_or(Failure::Broken("指すプロセスが無い"))?.process),
            Target::Node(_) | Target::PipeRead(_) | Target::PipeWrite(_) | Target::Fifo { .. } | Target::Socket(_) | Target::Inet(_) | Target::Route(_) | Target::Outside(_) | Target::Counter(_) | Target::Watcher(_) | Target::Notifier(_) | Target::Ring(_) | Target::Listener(_) | Target::Terminal { .. } => Err(Refusal::BadDescriptor.into()),
        }
    }

    /// スレッド `thread` を持つプロセスの番号。長でないスレッドでなければ、番号そのもの。
    ///
    /// # 契約
    /// - 後: 長でないスレッドは長のプロセス @test(thread_directories_match_linux)
    #[must_use]
    pub fn owner_of_thread(&self, thread: u32) -> u32 {
        self.tree.holder_of(thread).map(|process| process.0).absent(Absent::NotFound, thread)
    }

    /// プロセス `process` が終わった。指す記述子が読めるようになり、見張る epoll を起こす。
    ///
    /// # 契約
    /// - 後: `process` を指す記述子だけが読める @test(a_process_descriptor_is_readable_after_the_end)
    pub fn process_ended(&mut self, process: u32) {
        let mut ending = Vec::new();
        for (id, watched) in &mut self.table.watched_processes {
            if watched.process == process && !watched.ended {
                watched.ended = true;
                ending.push(*id);
            }
        }
        for id in ending {
            self.table.wake(id, Side::Both, 0x1);
        }
    }
}

impl Table {
    /// 最後の記述子の閉じた相手 `id` を忘れる。
    pub(crate) fn unwatch(&mut self, id: u64) {
        self.watched_processes.remove(&id);
    }

    /// 相手 `id` の、待たずにできること。
    pub(crate) fn watched_ready(&self, id: u64) -> Answer<Ready> {
        let read = self.watched_processes.get(&id).ok_or(Failure::Broken("指すプロセスが無い"))?.ended;
        Ok(Ready { read, write: false, ended: false, unread: false, banded: false, shut: false, urgent: false })
    }
}

#[cfg(test)]
mod tests;
