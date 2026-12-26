//! スレッドが自分について持つもの: 使う人、名前、やり直せる区間 (rseq) の届け。

use sake_num::{Absent, OrAbsent as _};
use std::ffi::CStr;

use sake_linux_core::priority::{Holder, Niceness};
use sake_linux_core::timer::Timer;

use crate::errno::Errno;
use crate::groups::Member;
use crate::usage::Account;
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
    identity: Identity,
    name: [u8; NAME],
    restartable: Option<Restartable>,
    /// このメモリを手放すときに 0 を書く番地 (clear_child_tid)。0 なら無い。
    cleared_at: u64,
    /// 使った資源の帳簿。
    pub(crate) account: Account,
    /// 写されてから、実行するファイルを入れ替えたか。
    executed: bool,
    /// プロセスの始まった時刻 (起動からのナノ秒)。
    pub(crate) started: u64,
    /// nice 値。
    pub(crate) niceness: Niceness,
    /// 実時間のタイマー。実行するファイルを入れ替えても残り、写した子には無い。
    pub(crate) timer: Timer,
}

/// `text` を名前の欄に収める。
///
/// # 契約
/// - 後: 先頭の 15 バイトまでと、残りの 0 @test(sake-linux thread::tests::names_come_from_the_last_part_of_the_path)
///
/// 篩型で絞らない: 切れ端はどの長さでも (先頭だけ写す)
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
///
/// 篩型で絞らない: 番号はどの値でも (ゲストが決める)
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
    /// 実行ファイル `path` を始めたばかりのスレッド。
    ///
    /// # 契約
    /// - 後: 名前は `path` の最後の `/` の後ろ @test(sake-linux thread::tests::names_come_from_the_last_part_of_the_path)
    pub(crate) fn new(path: &CStr, identity: Identity) -> Thread {
        let last = path.to_bytes().rsplit(|byte| *byte == b'/').next().absent(Absent::Empty, &[]);
        Thread { identity, name: field(last), restartable: None, cleared_at: 0, account: Account::default(), executed: true, started: 0, niceness: Niceness::default(), timer: Timer::OFF }
    }

    /// 実行ファイル `path` に入れ替わる。
    ///
    /// # 契約
    /// - 後: 使う人と始まった時刻と nice 値と、まだ手放していないメモリの 0 を書く番地は同じで、他は `path` を始めたばかりのスレッド @test(running_programs_match_linux) @test(processes_behave_like_linux)
    /// - 変える: self
    pub(crate) fn execute(&mut self, path: &CStr) {
        *self = Thread { cleared_at: self.cleared_at, account: self.account, started: self.started, niceness: self.niceness, timer: self.timer, ..Thread::new(path, self.identity) };
    }

    /// 使う人。
    pub(crate) const fn identity(&self) -> Identity {
        self.identity
    }

    /// このプロセスの、nice 値の判断に要るもの。
    pub(crate) const fn holder(&self) -> Holder {
        let Identity { process, process_group, user, .. } = self.identity;
        Holder { process, group: process_group, user, niceness: self.niceness }
    }

    /// このプロセスの、グループの判断に要るもの。
    pub(crate) const fn member(&self) -> Member {
        let Identity { process, parent, process_group, session, .. } = self.identity;
        Member { process, parent, group: process_group, session, executed: self.executed }
    }

    /// プロセスグループを `group` にする。
    ///
    /// # 契約
    /// - 前: `groups::join` が許した @caller
    /// - 後: グループは `group` @test(groups_behave_like_linux)
    /// - 変える: self.identity
    pub(crate) const fn join(&mut self, group: u32) {
        self.identity.process_group = group;
    }

    /// 新しいセッション `session` の長になる。
    ///
    /// # 契約
    /// - 前: `groups::lead` が許した @caller
    /// - 後: グループとセッションは `session` @test(groups_behave_like_linux)
    /// - 変える: self.identity
    pub(crate) const fn lead(&mut self, session: u32) {
        (self.identity.process_group, self.identity.session) = (session, session);
    }

    /// このスレッドのプロセスを写した、番号 `child` のプロセスのスレッド。
    ///
    /// # 契約
    /// - 後: 番号が `child` で親がこのプロセスで、0 を書く番地が `cleared_at` の、他は同じスレッド @test(processes_behave_like_linux)
    pub(crate) fn forked(&self, child: u32, cleared_at: u64) -> Thread {
        let mut thread = *self;
        thread.cleared_at = cleared_at;
        thread.identity.parent = self.identity.process;
        thread.identity.process = child;
        // (子の使った量は 0 から数える)
        thread.account = Account::default();
        thread.executed = false;
        thread.timer = Timer::OFF;
        thread
    }

    /// メモリを手放すときに 0 を書く番地を `at` にする。
    ///
    /// # 契約
    /// - 後: 番地は `at` @test(processes_behave_like_linux)
    /// - 変える: self.cleared_at
    pub(crate) const fn clear_at(&mut self, at: u64) {
        self.cleared_at = at;
    }

    /// メモリを手放す。0 を書く番地を返し、覚えた番地は無くなる。
    ///
    /// # 契約
    /// - 後: 覚えていた番地 (無ければ 0) @test(processes_behave_like_linux)
    /// - 変える: self.cleared_at
    pub(crate) const fn release(&mut self) -> u64 {
        std::mem::replace(&mut self.cleared_at, 0)
    }

    /// 親が先に終わったので、番号 1 のプロセスの子になる。
    ///
    /// # 契約
    /// - 後: 親の番号は 1 @test(processes_behave_like_linux)
    /// - 変える: self
    pub(crate) const fn adopted(&mut self) {
        self.identity.parent = 1;
    }

    /// 名前と、残りの 0。
    pub(crate) const fn name(&self) -> [u8; NAME] {
        self.name
    }

    /// # 契約
    /// - 後: 名前は `text` の先頭の 15 バイトまで @test(runtime_calls_match_linux)
    /// - 変える: self.name
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (先頭だけ写す)
    #[flux_rs::spec(fn(&mut Self, &[u8]))]
    pub(crate) fn rename(&mut self, text: &[u8]) {
        self.name = field(text);
    }

    /// setuid(2)。実・実効・保存のユーザーはいつも同じ。
    ///
    /// # 契約
    /// - 拒む: 番号が -1 なら EINVAL、特権が無く、今と違う番号なら EPERM
    /// - 後: ユーザーは `user` @test(sake-linux thread::tests::only_the_superuser_changes_identity) @test(runtime_calls_match_linux)
    /// - 変える: self.identity
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<u64, Errno>)]
    pub(crate) fn set_user(&mut self, user: u32) -> Result<u64, Errno> {
        self.identity.user = changed(self.identity.user, user, self.identity.user == 0)?;
        Ok(0)
    }

    /// setgid(2)。実・実効・保存のグループはいつも同じ。
    ///
    /// # 契約
    /// - 拒む: 番号が -1 なら EINVAL、特権が無く、今と違う番号なら EPERM
    /// - 後: グループは `group` @test(sake-linux thread::tests::only_the_superuser_changes_identity) @test(runtime_calls_match_linux)
    /// - 変える: self.identity
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<u64, Errno>)]
    pub(crate) fn set_group(&mut self, group: u32) -> Result<u64, Errno> {
        self.identity.group = changed(self.identity.group, group, self.identity.user == 0)?;
        Ok(0)
    }

    /// やり直せる区間を届ける。
    ///
    /// # 契約
    /// - 拒む: 旗があるか、並びの長さか境が正しくないか、違う並びを届けていれば EINVAL、印が違えば EPERM、同じものを届けていれば EBUSY
    /// - 後: `at` の `len` バイトを届けてある @test(runtime_calls_match_linux)
    /// - 変える: self.restartable
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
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
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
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
    /// - 変える: self.restartable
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
        assert_eq!(thread.identity(), someone(5));
        let mut thread = Thread::new(c"x", someone(0));
        assert_eq!([thread.set_group(9), thread.set_user(8), thread.set_user(0), thread.set_group(7)], [Ok(0), Ok(0), Err(Errno::NotPermitted), Err(Errno::NotPermitted)]);
        assert_eq!(thread.identity(), Identity { user: 8, group: 9, process: 3, parent: 2, process_group: 2, session: 1 });
    }
}
