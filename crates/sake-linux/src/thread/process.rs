//! プロセスが持ち、同じプロセスのスレッドが分け合うもの。

use sake_linux_core::status::HugePages;
use sake_linux_core::limits::Limits;
use sake_linux_core::jobcontrol::Job;
use sake_linux_core::priority::Holder;
use crate::groups::Member;
use sake_linux_core::{posix_timer::Alarms, signals::ProcessSignals};
use crate::usage::Account;
use crate::stack::Identity;
use super::Thread;
use sake_linux_core::userns::Global;

/// 動いているスレッドの識別。利用者とグループは始めの名前空間の番号で、ゲストへは名前空間の番号に言い換えて出す。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Living {
    /// ユーザー (実と実効は同じ)。
    pub(crate) user: Global,
    /// グループ (実と実効は同じ)。
    pub(crate) group: Global,
    /// プロセスの番号。
    pub(crate) process: u32,
    /// 親のプロセスの番号。
    pub(crate) parent: u32,
    /// プロセスグループ。
    pub(crate) process_group: u32,
    /// セッション。
    pub(crate) session: u32,
}

impl Living {
    /// 始めの名前空間の特権の利用者か (作った名前空間の中の権限は含まない)。
    pub(crate) const fn superuser(&self) -> bool {
        self.user.number() == 0
    }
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
    /// 資源の上限。写した子が継ぎ、実行するファイルを入れ替えても残る。
    pub(crate) limits: Limits,
    /// 透過的な大きいページ。写した子が継ぎ、実行するファイルを入れ替えても残る。
    pub(crate) huge_pages: HugePages,
    /// ジョブ制御の様子。
    pub(crate) job: Job,
    /// 呼び出しへ入ったとき、グループに外で見る親が居なかったか (制御端末を持つときだけ調べる)。
    pub(crate) orphaned: bool,
    /// 他のスレッドより先に終わった長のスレッドが、終わったときに持っていたもの。
    pub(crate) departed: Option<Thread>,
}

impl ProcessState {
    /// 番号が `identity` の、始めのプロセス。
    pub(crate) fn new(identity: Identity) -> ProcessState {
        let Identity { process, parent, process_group, session, .. } = identity;
        ProcessState { process, parent, process_group, session, account: Account::default(), executed: true, started: 0, timer: Alarms::default(), handlers: ProcessSignals::default(), job: Job::default(), limits: Limits::default(), huge_pages: HugePages::default(), orphaned: false, departed: None }
    }

    /// プロセスの番号。
    pub(crate) const fn number(&self) -> u32 {
        self.process
    }

    /// スレッド `thread` の識別。
    pub(crate) const fn identity(&self, thread: &Thread) -> Living {
        Living { user: thread.user, group: thread.group, process: self.process, parent: self.parent, process_group: self.process_group, session: self.session }
    }

    /// このプロセスの、グループの判断に要るもの。
    pub(crate) const fn member(&self) -> Member {
        Member { process: self.process, parent: self.parent, group: self.process_group, session: self.session, executed: self.executed }
    }

    /// このプロセスの番号 `number` のスレッド `thread` の、nice 値の判断に要るもの。`PRIO_PROCESS` は番号でスレッドを指す。
    pub(crate) const fn holder(&self, number: u32, thread: &Thread) -> Holder {
        Holder { process: number, group: self.process_group, user: thread.user.number(), niceness: thread.niceness, io: thread.io }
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
            limits: self.limits,
            huge_pages: self.huge_pages,
            orphaned: false,
            departed: None,
        }
    }

    /// 親が先に終わったので、引き取り手 `reaper` (PID の名前空間の番号 1) の子になる。
    ///
    /// # 契約
    /// - 後: 親の番号は `reaper` @test(processes_behave_like_linux)
    pub(crate) const fn adopted(&mut self, reaper: u32) {
        self.parent = reaper;
    }
}
