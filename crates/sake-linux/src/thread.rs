//! スレッドが自分について持つもの (使う人、名前、やり直せる区間 (rseq) の届け) と、同じプロセスのスレッドが分け合うもの
//! (番号、使った量、タイマー、シグナルの動作、ジョブ制御)。

use sake_num::{Absent, OrAbsent as _};
use std::ffi::CStr;

use sake_linux_core::persona::Persona;
use sake_linux_core::priority::Niceness;
use sake_linux_core::ioprio::IoPriority;
use sake_linux_core::ptrace::{Credentials, Onward, Tracee};

use crate::calls::Request;
use crate::mman::Waits;

use crate::errno::Errno;
use crate::usage::Usage;
use sake_linux_core::userns::{Global, Ids};
use crate::stack::Identity;

mod answering;
mod process;

pub(crate) use self::process::{Living, ProcessState};
pub(crate) use self::answering::Answering;

/// スレッドの名前の長さ (終わりの 0 を含む。TASK_COMM_LEN)。
pub(crate) const NAME: usize = 16;
/// 届ける並びの元の長さ (ORIG_RSEQ_SIZE)。
const RECORD: u32 = 32;
/// 届ける並びの番地の境。
const ALIGNMENT: u64 = 32;
/// やり直せる区間の届け。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Restartable {
    at: u64,
    len: u32,
    signature: u32,
}

/// スレッドが自分について持つもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Thread {
    /// ユーザー (実と実効は同じ)。始めの名前空間の番号。
    user: Global,
    /// グループ (実と実効は同じ)。始めの名前空間の番号。
    group: Global,
    /// 他のプロセスに中身を読ませてよいか (PR_GET_DUMPABLE)。識別を替えると偽になる。
    dumpable: bool,
    name: [u8; NAME],
    restartable: Option<Restartable>,
    /// このメモリを手放すときに 0 を書く番地 (clear_child_tid)。0 なら無い。
    cleared_at: u64,
    /// robust futex の並びの頭 (`set_robust_list`)。0 なら無い。
    robust: u64,
    /// nice 値。
    pub(crate) niceness: Niceness,
    /// I/O の優先度。
    pub(crate) io: IoPriority,
    /// `personality` の旗。
    pub(crate) persona: Persona,
    /// このスレッドの使った量 (RUSAGE_THREAD)。メモリの最大はプロセスが数える。
    pub(crate) used: Usage,
    /// 追われていれば (ptrace)、その様子。
    pub(crate) trace: Option<Tracee>,
    /// 追う側が再開で注ぎ込んだシグナルの、まだ行っていない扱い。
    pub(crate) onward: Option<Onward>,
    /// 追われている間にシグナルが呼び出しを中断して、やり直すかをまだ決めていない。
    pub(crate) interrupted: bool,
    /// 一命令の実行を終えたことを、まだ知らせていない (PTRACE_SINGLESTEP)。
    pub(crate) stepped: bool,
    /// 入りで止まっている間に追うのをやめられ、これから行うシステムコールがあるか。
    pub(crate) entered: bool,
    /// 中断した時間の待ちを `restart_syscall` で続けるときの、元の呼び出し。
    pub(crate) resumable: Option<(Request, Waits)>,
    /// 追う側への知らせで止まる呼び出しの、戻す前の答え。
    pub(crate) answering: Option<Answering>,
}

/// `text` を名前の欄に収める。
///
/// # 契約
/// - 後: 先頭の 15 バイトまでと、残りの 0 @test(sake-linux thread::tests::names_come_from_the_last_part_of_the_path)
fn field(text: &[u8]) -> [u8; NAME] {
    let mut name = [0; NAME];
    for (to, from) in name.iter_mut().take(NAME.saturating_sub(1)).zip(text) {
        *to = *from;
    }
    name
}

/// 使う人の番号を替えるときの、新しい番号。`wanted` は呼んだプロセスの名前空間の番号で、`ids` が始めの番号にする。
///
/// # 契約
/// - 拒む: 対応の無い番号 (-1 を含む) なら EINVAL、特権が無く、今と違う番号なら EPERM
/// - 後: `wanted` の指す始めの番号 @test(sake-linux thread::tests::only_the_superuser_changes_identity)
const fn changed(now: Global, wanted: u32, ids: Ids, privileged: bool) -> Result<Global, Errno> {
    let Some(wanted) = ids.global(wanted) else { return Err(Errno::Invalid) };
    if privileged || now.number() == wanted.number() {
        Ok(wanted)
    } else {
        Err(Errno::NotPermitted)
    }
}

impl Thread {
    /// 実行ファイル `path` を始めたばかりの、`identity` の使う人のスレッド。
    ///
    /// # 契約
    /// - 後: 名前は `path` の最後の `/` の後ろ @test(sake-linux thread::tests::names_come_from_the_last_part_of_the_path)
    pub(crate) fn new(path: &CStr, identity: Identity) -> Thread {
        let last = path.to_bytes().rsplit(|byte| *byte == b'/').next().absent(Absent::Empty, &[]);
        Thread { user: Global::new(identity.user), group: Global::new(identity.group), dumpable: true, name: field(last), restartable: None, cleared_at: 0, robust: 0, niceness: Niceness::default(), io: IoPriority::default(), persona: Persona::default(), used: Usage::default(), trace: None, onward: None, interrupted: false, stepped: false, entered: false, resumable: None, answering: None }
    }

    /// 実行ファイル `path` に入れ替わる。
    ///
    /// # 契約
    /// - 後: 使う人と nice 値と振る舞いの旗と、まだ手放していないメモリの 0 を書く番地は同じで、他は `path` を始めたばかりのスレッド @test(running_programs_match_linux) @test(processes_behave_like_linux)
    pub(crate) fn execute(&mut self, path: &CStr) {
        let last = path.to_bytes().rsplit(|byte| *byte == b'/').next().absent(Absent::Empty, &[]);
        self.name = field(last);
        self.restartable = None;
        self.dumpable = true;
    }

    /// ユーザーの番号。
    pub(crate) const fn user(&self) -> Global {
        self.user
    }

    /// このスレッドの資格。
    pub(crate) const fn credentials(&self) -> Credentials {
        Credentials { user: self.user, group: self.group, dumpable: self.dumpable }
    }

    /// 他のプロセスに中身を読ませてよいかを `dumpable` にする。
    pub(crate) const fn dump(&mut self, dumpable: bool) {
        self.dumpable = dumpable;
    }

    /// このスレッドを写したプロセスの、0 を書く番地が `cleared_at` のスレッド。
    ///
    /// # 契約
    /// - 後: 0 を書く番地が `cleared_at` で、指定なしの I/O の優先度は引き継がず、他は同じスレッド @test(processes_behave_like_linux)
    pub(crate) fn forked(&self, cleared_at: u64) -> Thread {
        let mut thread = *self;
        thread.io = self.io.inherited();
        thread.cleared_at = cleared_at;
        thread.robust = 0;
        thread.used = Usage::default();
        // (子は追われない)
        (thread.trace, thread.onward, thread.interrupted, thread.stepped, thread.entered, thread.resumable, thread.answering) = (None, None, false, false, false, None, None);
        thread
    }

    /// robust futex の並びの頭を `head` にする。
    pub(crate) const fn guard(&mut self, head: u64) {
        self.robust = head;
    }

    /// メモリを手放すので、robust futex の並びの頭を返して忘れる。
    ///
    /// # 契約
    /// - 後: 頭 (無ければ 0)。二度目は 0 @test(handlers_run_like_linux)
    pub(crate) const fn unguard(&mut self) -> u64 {
        std::mem::replace(&mut self.robust, 0)
    }

    /// メモリを手放すときに 0 を書く番地を `at` にする。
    ///
    /// # 契約
    /// - 後: 番地は `at` @test(processes_behave_like_linux)
    pub(crate) const fn clear_at(&mut self, at: u64) {
        self.cleared_at = at;
    }

    /// メモリを手放す。0 を書く番地を返し、覚えた番地は無くなる。
    ///
    /// # 契約
    /// - 後: 覚えていた番地 (無ければ 0) @test(processes_behave_like_linux)
    pub(crate) const fn release(&mut self) -> u64 {
        std::mem::replace(&mut self.cleared_at, 0)
    }

    /// 名前と、残りの 0。
    pub(crate) const fn name(&self) -> [u8; NAME] {
        self.name
    }

    /// # 契約
    /// - 後: 名前は `text` の先頭の 15 バイトまで @test(runtime_calls_match_linux)
    #[flux_rs::spec(fn(&mut Self, &[u8]))]
    pub(crate) fn rename(&mut self, text: &[u8]) {
        self.name = field(text);
    }

    /// setuid(2)。実・実効・保存のユーザーはいつも同じ。
    ///
    /// # 契約
    /// - 拒む: 対応の無い番号なら EINVAL、特権が無く、今と違う番号なら EPERM
    /// - 後: ユーザーは `user` @test(sake-linux thread::tests::only_the_superuser_changes_identity) @test(runtime_calls_match_linux)
    #[flux_rs::spec(fn(&mut Self, u32, Ids, bool) -> Result<u64, Errno>)]
    pub(crate) fn set_user(&mut self, user: u32, ids: Ids, capable: bool) -> Result<u64, Errno> {
        let changed = changed(self.user, user, ids, capable || self.user.number() == 0)?;
        self.dumpable &= changed == self.user;
        self.user = changed;
        Ok(0)
    }

    /// setgid(2)。実・実効・保存のグループはいつも同じ。
    ///
    /// # 契約
    /// - 拒む: 番号が -1 なら EINVAL、特権が無く、今と違う番号なら EPERM
    /// - 後: グループは `group` @test(sake-linux thread::tests::only_the_superuser_changes_identity) @test(runtime_calls_match_linux)
    #[flux_rs::spec(fn(&mut Self, u32, Ids, bool) -> Result<u64, Errno>)]
    pub(crate) fn set_group(&mut self, group: u32, ids: Ids, capable: bool) -> Result<u64, Errno> {
        let changed = changed(self.group, group, ids, capable || self.user.number() == 0)?;
        self.dumpable &= changed == self.group;
        self.group = changed;
        Ok(0)
    }

    /// やり直せる区間を届ける。
    ///
    /// # 契約
    /// - 拒む: 旗があるか、並びの長さか境が正しくないか、違う並びを届けていれば EINVAL、印が違えば EPERM、同じものを届けていれば EBUSY
    /// - 後: `at` の `len` バイトを届けてある @test(runtime_calls_match_linux)
    #[flux_rs::spec(fn(&mut Self, u64, u32, u32, u32) -> Result<(), Errno>)]
    pub(crate) fn register(&mut self, at: u64, len: u32, flags: u32, signature: u32) -> Result<(), Errno> {
        if flags != 0 {
            return Err(Errno::Invalid);
        }
        if self.restartable.is_some() {
            self.registered(at, len, signature)?;
            return Err(Errno::Busy);
        }
        if len < RECORD || !at.is_multiple_of(ALIGNMENT) {
            return Err(Errno::Invalid);
        }
        self.restartable = Some(Restartable { at, len, signature });
        Ok(())
    }

    /// 届けてある並びが、この並びであることを確かめる。
    ///
    /// # 契約
    /// - 拒む: 届けていないか、違う並びなら EINVAL、印が違えば EPERM
    /// - 後: 届けてあるのは `at` の `len` バイトで、印は `signature` @test(runtime_calls_match_linux)
    pub(crate) const fn registered(&self, at: u64, len: u32, signature: u32) -> Result<(), Errno> {
        match self.restartable {
            Some(now) if at != 0 && now.at == at && now.len == len => if now.signature == signature { Ok(()) } else { Err(Errno::NotPermitted) },
            Some(_) | None => Err(Errno::Invalid),
        }
    }

    /// 届けを取り消す。
    ///
    /// # 契約
    /// - 後: 何も届けていない @test(runtime_calls_match_linux)
    pub(crate) const fn unregister(&mut self) {
        self.restartable = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn someone(user: u32) -> Identity {
        Identity { user, group: 7, process: 3, parent: 2, process_group: 2, session: 1 }
    }

    #[test]
    fn names_come_from_the_last_part_of_the_path() {
        let named = |path| Thread::new(path, someone(1)).name();
        assert_eq!(&named(c"/usr/bin/busybox"), b"busybox\0\0\0\0\0\0\0\0\0");
        assert_eq!(&named(c"x"), b"x\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0");
        assert_eq!(&named(c"./0123456789abcdefgh"), b"0123456789abcde\0");
    }

    fn user(thread: &mut Thread, wanted: u32) -> Result<u64, Errno> {
        thread.set_user(wanted, Ids::Initial, false)
    }

    fn group(thread: &mut Thread, wanted: u32) -> Result<u64, Errno> {
        thread.set_group(wanted, Ids::Initial, false)
    }

    fn numbers(living: Living) -> (u32, u32) {
        (living.user.number(), living.group.number())
    }

    #[test]
    fn only_the_superuser_changes_identity() {
        let mut thread = Thread::new(c"x", someone(5));
        assert_eq!([user(&mut thread, 5), user(&mut thread, 0), user(&mut thread, u32::MAX)], [Ok(0), Err(Errno::NotPermitted), Err(Errno::Invalid)]);
        assert_eq!([group(&mut thread, 7), group(&mut thread, 0), group(&mut thread, u32::MAX)], [Ok(0), Err(Errno::NotPermitted), Err(Errno::Invalid)]);
        assert_eq!(numbers(ProcessState::new(someone(5)).identity(&thread)), (5, 7));
        let mut thread = Thread::new(c"x", someone(0));
        assert_eq!([group(&mut thread, 9), user(&mut thread, 8), user(&mut thread, 0), group(&mut thread, 7)], [Ok(0), Ok(0), Err(Errno::NotPermitted), Err(Errno::NotPermitted)]);
        assert_eq!(numbers(ProcessState::new(someone(0)).identity(&thread)), (8, 9));
    }
}
