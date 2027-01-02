//! process_vm_readv・process_vm_writev: 二つのプロセスのメモリの間で写す。追っていなくてもよい。

use sake_linux_core::userns::places::Asker;
use sake_linux_core::userns::table::Users;

mod memory_file;

use crate::calls::PeerMemory;
use crate::end::{Case, End};
use crate::errno::Errno;
use crate::machine::Machine;
use super::options::Memories;
use super::table::Task;
use super::{Processes, failure};

/// 一度に写す長さ。
const PIECE: u64 = 1 << 16;

/// 並びの中の、まだ写していない所。
struct Cursor<'a> {
    rest: std::slice::Iter<'a, (u64, u64)>,
    at: u64,
    left: u64,
}

impl<'a> Cursor<'a> {
    fn new(pieces: &'a [(u64, u64)]) -> Cursor<'a> {
        Cursor { rest: pieces.iter(), at: 0, left: 0 }
    }

    /// 続けて写せる番地と長さ。並びを終えていれば `None`。
    fn next(&mut self) -> Option<(u64, u64)> {
        while self.left == 0 {
            let &(at, len) = self.rest.next()?;
            (self.at, self.left) = (at, len);
        }
        Some((self.at, self.left))
    }

    const fn take(&mut self, len: u64) {
        self.at = self.at.wrapping_add(len);
        self.left = self.left.saturating_sub(len);
    }
}

impl<M: Machine> Processes<M> {
    /// 相手のスレッドの番号 `thread` の空間。呼んだプロセスが写してよい相手だけ。
    fn peer(&self, task: &Task<M::Cpu>, thread: u32, users: &Users) -> Result<Result<kome::ProcessId, Errno>, Case> {
        let pid = task.process.number();
        if thread == pid || thread == task.thread || self.tasks.sibling(pid, thread).is_some() {
            return Ok(Ok(task.placed.process));
        }
        let mine = task.own.credentials();
        // (実行の外のプロセスのメモリは持たない)
        if thread == self.outer.process || self.outsiders.iter().any(|holder| holder.process == thread) {
            return if mine.user.number() == 0 { Err(Case::OtherProcess) } else { Ok(Err(Errno::NotPermitted)) };
        }
        let Some((held, entry)) = self.tasks.thread(thread) else { return Ok(Err(Errno::NoProcess)) };
        // (追い始めと同じ判断。利用者の名前空間の権限が届かない相手は読めない)
        let reach = users.reach(Asker { process: pid, user: mine.user }, held.number());
        if !mine.may_attach(entry.strand.own.credentials(), reach) {
            return Ok(Err(Errno::NotPermitted));
        }
        Ok(Ok(entry.strand.placed.process))
    }

    /// `moving` の範囲を写し、戻す答えを返す。
    ///
    /// # 契約
    /// - 拒む: いない相手は ESRCH、追えない資格の相手は EPERM、一つも写せなければ EFAULT
    /// - 後: 読めて書けた長さ。触れられない番地に当たれば、その前まで @test(ptrace_behaves_like_linux)
    /// - 失敗: 変えうる self, memories — 途中まで写して止まる
    pub(super) fn move_memory(&self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, moving: &PeerMemory, users: &Users) -> Result<Result<u64, Case>, End> {
        let other = match self.peer(task, moving.process, users) {
            Ok(Ok(other)) => other,
            Ok(Err(errno)) => return Ok(Ok(failure(errno))),
            Err(case) => return Ok(Err(case)),
        };
        let own = task.placed.process;
        let (from, to) = if moving.write { (own, other) } else { (other, own) };
        let (source, target) = if moving.write { (&moving.local, &moving.remote) } else { (&moving.remote, &moving.local) };
        let (mut source, mut target) = (Cursor::new(source), Cursor::new(target));
        let mut moved: u64 = 0;
        while let (Some((read_at, readable)), Some((write_at, writable))) = (source.next(), target.next()) {
            let wanted = readable.min(writable).min(PIECE);
            let Ok(length) = usize::try_from(wanted) else { return Err(crate::end::state("写す長さ")) };
            let mut bytes = vec![0; length];
            let read = memories.of(from)?.copy_in(read_at, &mut bytes)?;
            let Some(got) = bytes.get(..read) else { return Err(crate::end::state("読んだ長さ")) };
            let wrote = memories.of(to)?.copy_out(write_at, got)?;
            let done = sake_mem::guest::len64(wrote);
            moved = moved.saturating_add(done);
            if done < wanted {
                break;
            }
            source.take(done);
            target.take(done);
        }
        // (写す長さはあるので、0 なら始めの番地に触れられない)
        Ok(Ok(if moved == 0 { failure(Errno::BadAddress) } else { moved }))
    }
}
