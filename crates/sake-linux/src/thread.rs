//! スレッドが自分について持つもの (使う人、名前、やり直せる区間 (rseq) の届け) と、同じプロセスのスレッドが分け合うもの
//! (番号、使った量、タイマー、シグナルの動作、ジョブ制御)。

use sake_num::{Absent, OrAbsent as _};
use std::ffi::CStr;

use sake_linux_core::jobcontrol::Job;
use sake_linux_core::persona::Persona;
use sake_linux_core::priority::{Holder, Niceness};
use sake_linux_core::{posix_timer::Alarms, signals::ProcessSignals};

use crate::errno::Errno;
use crate::groups::Member;
use crate::usage::{Account, Usage};
use crate::stack::Identity;

/// スレッドの名前の長さ (終わりの 0 を含む。TASK_COMM_LEN)。
pub(crate) const NAME: usize = 16;
/// 届ける並びの元の長さ (ORIG_RSEQ_SIZE)。
const RECORD: u32 = 32;
/// 届ける並びの番地の境。
const ALIGNMENT: u64 = 32;
/// 識別に使えない値 (-1)。
const NOBODY: u32 = u32::MAX;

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
    /// ユーザー (実と実効は同じ)。
    user: u32,
    /// グループ (実と実効は同じ)。
    group: u32,
    name: [u8; NAME],
    restartable: Option<Restartable>,
    /// このメモリを手放すときに 0 を書く番地 (clear_child_tid)。0 なら無い。
    cleared_at: u64,
    /// robust futex の並びの頭 (`set_robust_list`)。0 なら無い。
    robust: u64,
    /// nice 値。
    pub(crate) niceness: Niceness,
    /// `personality` の旗。
    pub(crate) persona: Persona,
    /// このスレッドの使った量 (RUSAGE_THREAD)。メモリの最大はプロセスが数える。
    pub(crate) used: Usage,
}

/// プロセスが持つもの。同じプロセスのスレッドは一つを分け合う。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ProcessState {
    /// プロセスの番号。
    process: u32,
    /// 親のプロセスの番号。
    parent: u32,
    /// プロセスグループの番号。
    process_group: u32,
    /// セッションの番号。
    session: u32,
    /// 使った資源の帳簿。
    pub(crate) account: Account,
    /// 写されてから、実行するファイルを入れ替えたか。
    executed: bool,
    /// プロセスの始まった時刻 (起動からのナノ秒)。
    pub(crate) started: u64,
    /// タイマー。実行するファイルを入れ替えても `ITIMER_REAL` は残り、写した子にはどれも無い。
    pub(crate) timer: Alarms,
    /// シグナルの動作と、プロセスへ送られたシグナル。
    pub(crate) handlers: ProcessSignals,
    /// ジョブ制御の様子。
    pub(crate) job: Job,
    /// 他のスレッドより先に終わった長のスレッドが、終わったときに持っていたもの。
    pub(crate) departed: Option<Thread>,
}

impl ProcessState {
    /// 番号が `identity` の、始めのプロセス。
    pub(crate) fn new(identity: Identity) -> ProcessState {
        let Identity { process, parent, process_group, session, .. } = identity;
        ProcessState { process, parent, process_group, session, account: Account::default(), executed: true, started: 0, timer: Alarms::default(), handlers: ProcessSignals::default(), job: Job::default(), departed: None }
    }

    /// プロセスの番号。
    pub(crate) const fn number(&self) -> u32 {
        self.process
    }

    /// スレッド `thread` の識別。
    pub(crate) const fn identity(&self, thread: &Thread) -> Identity {
        Identity { user: thread.user, group: thread.group, process: self.process, parent: self.parent, process_group: self.process_group, session: self.session }
    }

    /// このプロセスの、グループの判断に要るもの。
    pub(crate) const fn member(&self) -> Member {
        Member { process: self.process, parent: self.parent, group: self.process_group, session: self.session, executed: self.executed }
    }

    /// このプロセスの番号 `number` のスレッド `thread` の、nice 値の判断に要るもの。`PRIO_PROCESS` は番号でスレッドを指す。
    pub(crate) const fn holder(&self, number: u32, thread: &Thread) -> Holder {
        Holder { process: number, group: self.process_group, user: thread.user, niceness: thread.niceness }
    }

    /// 実行するファイルが入れ替わる。
    ///
    /// # 契約
    /// - 後: 番号と使った量と始まった時刻と `ITIMER_REAL` は同じで `timer_create` のタイマーは無く、シグナルの動作は無視の他が既定になる @test(running_programs_match_linux) @test(processes_behave_like_linux)
    pub(crate) fn execute(&mut self) {
        self.executed = true;
        self.departed = None;
        self.timer.execute();
        self.handlers.execute();
    }

    /// プロセスグループを `group` にする。
    ///
    /// # 契約
    /// - 前: `groups::join` が許した @caller
    /// - 後: グループは `group` @test(groups_behave_like_linux)
    pub(crate) const fn join(&mut self, group: u32) {
        self.process_group = group;
    }

    /// 新しいセッション `session` の長になる。
    ///
    /// # 契約
    /// - 前: `groups::lead` が許した @caller
    /// - 後: グループとセッションは `session` @test(groups_behave_like_linux)
    pub(crate) const fn lead(&mut self, session: u32) {
        (self.process_group, self.session) = (session, session);
    }

    /// このプロセスを写した、番号 `child` のプロセス。
    ///
    /// # 契約
    /// - 後: 番号が `child` で親がこのプロセスで、グループとセッションと始まった時刻と、シグナルの動作は同じ。使った量は 0、タイマーは無く、残っているシグナルは無い @test(processes_behave_like_linux)
    pub(crate) fn forked(&self, child: u32) -> ProcessState {
        ProcessState {
            process: child,
            parent: self.process,
            process_group: self.process_group,
            session: self.session,
            // (子の使った量は 0 から数える)
            account: Account::default(),
            executed: false,
            started: self.started,
            timer: Alarms::default(),
            handlers: self.handlers.forked(),
            job: Job::default(),
            departed: None,
        }
    }

    /// 親が先に終わったので、番号 1 のプロセスの子になる。
    ///
    /// # 契約
    /// - 後: 親の番号は 1 @test(processes_behave_like_linux)
    pub(crate) const fn adopted(&mut self) {
        self.parent = 1;
    }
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

/// 使う人の番号を替えるときの、新しい番号。
///
/// # 契約
/// - 拒む: 番号が -1 なら EINVAL、特権 (ユーザー 0) が無く、今と違う番号なら EPERM
/// - 後: `wanted` @test(sake-linux thread::tests::only_the_superuser_changes_identity)
const fn changed(now: u32, wanted: u32, privileged: bool) -> Result<u32, Errno> {
    if wanted == NOBODY {
        Err(Errno::Invalid)
    } else if privileged || now == wanted {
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
        Thread { user: identity.user, group: identity.group, name: field(last), restartable: None, cleared_at: 0, robust: 0, niceness: Niceness::default(), persona: Persona::default(), used: Usage::default() }
    }

    /// 実行ファイル `path` に入れ替わる。
    ///
    /// # 契約
    /// - 後: 使う人と nice 値と振る舞いの旗と、まだ手放していないメモリの 0 を書く番地は同じで、他は `path` を始めたばかりのスレッド @test(running_programs_match_linux) @test(processes_behave_like_linux)
    pub(crate) fn execute(&mut self, path: &CStr) {
        let last = path.to_bytes().rsplit(|byte| *byte == b'/').next().absent(Absent::Empty, &[]);
        self.name = field(last);
        self.restartable = None;
    }

    /// ユーザーの番号。
    pub(crate) const fn user(&self) -> u32 {
        self.user
    }

    /// このスレッドを写したプロセスの、0 を書く番地が `cleared_at` のスレッド。
    ///
    /// # 契約
    /// - 後: 0 を書く番地が `cleared_at` で、他は同じスレッド @test(processes_behave_like_linux)
    pub(crate) fn forked(&self, cleared_at: u64) -> Thread {
        let mut thread = *self;
        thread.cleared_at = cleared_at;
        thread.robust = 0;
        thread.used = Usage::default();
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
    /// - 拒む: 番号が -1 なら EINVAL、特権が無く、今と違う番号なら EPERM
    /// - 後: ユーザーは `user` @test(sake-linux thread::tests::only_the_superuser_changes_identity) @test(runtime_calls_match_linux)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<u64, Errno>)]
    pub(crate) fn set_user(&mut self, user: u32) -> Result<u64, Errno> {
        self.user = changed(self.user, user, self.user == 0)?;
        Ok(0)
    }

    /// setgid(2)。実・実効・保存のグループはいつも同じ。
    ///
    /// # 契約
    /// - 拒む: 番号が -1 なら EINVAL、特権が無く、今と違う番号なら EPERM
    /// - 後: グループは `group` @test(sake-linux thread::tests::only_the_superuser_changes_identity) @test(runtime_calls_match_linux)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<u64, Errno>)]
    pub(crate) fn set_group(&mut self, group: u32) -> Result<u64, Errno> {
        self.group = changed(self.group, group, self.user == 0)?;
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

    #[test]
    fn only_the_superuser_changes_identity() {
        let mut thread = Thread::new(c"x", someone(5));
        assert_eq!([thread.set_user(5), thread.set_user(0), thread.set_user(NOBODY)], [Ok(0), Err(Errno::NotPermitted), Err(Errno::Invalid)]);
        assert_eq!([thread.set_group(7), thread.set_group(0), thread.set_group(NOBODY)], [Ok(0), Err(Errno::NotPermitted), Err(Errno::Invalid)]);
        assert_eq!(ProcessState::new(someone(5)).identity(&thread), someone(5));
        let mut thread = Thread::new(c"x", someone(0));
        assert_eq!([thread.set_group(9), thread.set_user(8), thread.set_user(0), thread.set_group(7)], [Ok(0), Ok(0), Err(Errno::NotPermitted), Err(Errno::NotPermitted)]);
        assert_eq!(ProcessState::new(someone(0)).identity(&thread), Identity { user: 8, group: 9, process: 3, parent: 2, process_group: 2, session: 1 });
    }
}
