//! `ptrace(2)` の、追う側と追われるスレッドの間の状態と判断。レジスタとメモリには触れない。
//!
//! 追われるスレッドは、止まる理由 ([`Stop`]) ごとに止まり、追う側が [`Tracee::resume`] で進めるまで動かない。

use crate::userns::Global;
use crate::userns::places::Reach;
use crate::errno::Errno;
use crate::signal::Signal;
use crate::signals::Cause;

pub mod arm_hardware;
mod follow;
pub mod hardware;
mod inquiry;
mod layout;
mod request;
mod rewritten;
mod stop;
pub use self::request::{Request, Options};
pub use self::stop::{Stop, Origin, Onward};
pub use self::follow::{Birth, Born, Event, Events, Following, Happening};
pub use self::inquiry::{register_set, described, Regset, Called, Range, Place};
pub use self::layout::Layout;
pub use self::rewritten::Rewritten;

/// 再開の仕方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// 次の停止の理由まで進む (PTRACE_CONT)。
    Run,
    /// システムコールの出入りでも止まる (PTRACE_SYSCALL)。
    Calls,
    /// 一命令ごとに止まる (PTRACE_SINGLESTEP)。
    Step,
}

/// 追われているスレッドの、システムコールの進み具合。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    /// 呼び出しの外。
    #[default]
    Outside,
    /// 入りで止まった。再開したら呼び出しを行う。
    Entered,
    /// seccomp の知らせで止まった。再開したら濾過をもう一度当てて、呼び出しを行う。
    Filtered,
    /// 呼び出しを行っている。命令へ戻る前に、頼まれていれば出で止まる。
    Running,
}

/// 追われているスレッドの様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tracee {
    tracer: u32,
    options: Options,
    mode: Mode,
    stop: Option<Stop>,
    unreported: bool,
    /// PTRACE_SEIZE で追っている。
    seized: bool,
    /// 停止のまま、次の出来事を待っている (PTRACE_LISTEN)。
    listening: bool,
    phase: Phase,
    /// この停止で追う側の書いた siginfo。
    written: Option<Rewritten>,
}

impl Tracee {
    /// 番号 `tracer` のプロセスに追われ始めたスレッド。
    ///
    /// # 契約
    /// - 後: 止まっておらず、呼び出しの外 @test(sake-linux-core ptrace::tests::a_stop_is_reported_once)
    #[must_use]
    pub const fn new(tracer: u32) -> Tracee {
        Tracee { tracer, options: Options { marks_calls: false, kills_on_exit: false, events: Events::NONE, suspends_seccomp: false }, mode: Mode::Run, stop: None, unreported: false, seized: false, listening: false, phase: Phase::Outside, written: None }
    }

    /// 番号 `tracer` のプロセスに、PTRACE_SEIZE で旗 `options` と共に追われ始めたスレッド。
    ///
    /// # 契約
    /// - 後: 止まっておらず、追う側は `tracer` で、旗は `options` @test(sake-linux-core ptrace::tests::only_a_seized_tracee_listens)
    #[must_use]
    pub const fn seize(tracer: u32, options: Options) -> Tracee {
        let mut tracee = Tracee::new(tracer);
        (tracee.seized, tracee.options) = (true, options);
        tracee
    }

    /// このスレッドの作った子の、追われ始めの様子。追う側と旗と追い方は同じ。
    ///
    /// # 契約
    /// - 後: 止まっておらず、追う側と旗と追い方は親と同じ @test(sake-linux-core ptrace::tests::events_follow_the_options)
    #[must_use]
    pub const fn inherited(&self) -> Tracee {
        let mut tracee = Tracee::new(self.tracer);
        (tracee.seized, tracee.options) = (self.seized, self.options);
        tracee
    }

    /// PTRACE_SEIZE で追っているか。
    #[must_use]
    pub const fn seized(&self) -> bool {
        self.seized
    }

    /// PTRACE_LISTEN で、出来事を待っているか。
    #[must_use]
    pub const fn listening(&self) -> bool {
        self.listening
    }

    /// PTRACE_LISTEN。
    ///
    /// # 契約
    /// - 拒む: PTRACE_SEIZE で追い、PTRACE_EVENT_STOP で止まっていなければ EIO
    /// - 後: 停止のまま出来事を待つ @test(sake-linux-core ptrace::tests::only_a_seized_tracee_listens)
    /// - 失敗: 何も変えない @test(sake-linux-core ptrace::tests::only_a_seized_tracee_listens)
    pub const fn listen(&mut self) -> Result<(), Errno> {
        if !self.seized || !matches!(self.stop, Some(Stop::Event(_))) {
            return Err(Errno::Io);
        }
        (self.listening, self.unreported) = (true, false);
        Ok(())
    }

    /// 出来事が起きたので、待つのをやめて走り出す (すぐに次の停止になる)。
    ///
    /// # 契約
    /// - 後: 止まっておらず、待っていない @test(sake-linux-core ptrace::tests::only_a_seized_tracee_listens)
    pub const fn wake(&mut self) {
        (self.stop, self.listening, self.unreported) = (None, false, false);
    }

    /// 追う側の頼みを受けられる停止の理由。出来事を待っている間は `None`。
    #[must_use]
    pub const fn answering(&self) -> Option<Stop> {
        if self.listening { None } else { self.stop }
    }

    /// 追う側のプロセスの番号。
    #[must_use]
    pub const fn tracer(&self) -> u32 {
        self.tracer
    }

    /// 頼まれた旗。
    #[must_use]
    pub const fn options(&self) -> Options {
        self.options
    }

    /// 旗を `options` にする。
    pub const fn set_options(&mut self, options: Options) {
        self.options = options;
    }

    /// 再開の仕方。
    #[must_use]
    pub const fn mode(&self) -> Mode {
        self.mode
    }

    /// システムコールの進み具合。
    #[must_use]
    pub const fn phase(&self) -> Phase {
        self.phase
    }

    /// システムコールの進み具合を `phase` にする。
    pub const fn advance(&mut self, phase: Phase) {
        self.phase = phase;
    }

    /// 止まっている理由。進めるなら `None`。
    #[must_use]
    pub const fn stopped(&self) -> Option<Stop> {
        self.stop
    }

    /// `stop` で止まる。
    ///
    /// # 契約
    /// - 後: 止まり、まだ知らせていない @test(sake-linux-core ptrace::tests::a_stop_is_reported_once)
    pub const fn halt(&mut self, stop: Stop) {
        (self.stop, self.unreported, self.listening) = (Some(stop), true, false);
        self.written = None;
    }

    /// まだ追う側に知らせていない停止。
    ///
    /// # 契約
    /// - 後: 止まって [`Tracee::reported`] の前だけ `Some` @test(sake-linux-core ptrace::tests::a_stop_is_reported_once)
    #[must_use]
    pub const fn unreported(&self) -> Option<Stop> {
        if self.unreported { self.stop } else { None }
    }

    /// 停止を知らせ終えた。
    pub const fn reported(&mut self) {
        self.unreported = false;
    }

    /// 追う側がこの停止の siginfo を書き換える。
    ///
    /// # 契約
    /// - 拒む: 止まっていなければ ESRCH、グループの停止は EINVAL
    /// - 後: 次に止まるか進むまで、この siginfo を持つ @test(sake-linux-core ptrace::tests::written_siginfo_replaces_the_cause)
    pub const fn rewrite(&mut self, info: Rewritten) -> Result<(), Errno> {
        match self.stop {
            None => Err(Errno::NoProcess),
            Some(Stop::Group(_)) => Err(Errno::Invalid),
            Some(_) => {
                self.written = Some(info);
                Ok(())
            }
        }
    }

    /// この停止で追う側の書いた siginfo。
    #[must_use]
    pub const fn written(&self) -> Option<Rewritten> {
        self.written
    }

    /// 止まっているスレッドを `mode` で進める。`data` は注ぎ込むシグナルの番号 (0 は無し)。
    ///
    /// # 契約
    /// - 拒む: 止まっていなければ ESRCH、`data` が 64 より大きければ EIO
    /// - 後: 進めるようになり、注ぎ込むシグナルの扱いを返す @test(sake-linux-core ptrace::tests::signals_go_on_only_from_a_stop)
    /// - 失敗: 何も変えない @test(sake-linux-core ptrace::tests::signals_go_on_only_from_a_stop)
    pub fn resume(&mut self, mode: Mode, data: u64, tracer: Cause) -> Result<Onward, Errno> {
        let Some(stop) = self.stop else { return Err(Errno::NoProcess) };
        let signal = match data {
            0 => None,
            number => Some(u32::try_from(number).ok().and_then(Signal::numbered).ok_or(Errno::Io)?),
        };
        (self.stop, self.unreported, self.mode) = (None, false, mode);
        Ok(stop.onward(signal, tracer, self.written.take()))
    }
}

/// 追う側と追われる側の資格。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Credentials {
    /// ユーザー (実と実効と保存は同じ)。始めの名前空間の番号。
    pub user: Global,
    /// グループ (実と実効と保存は同じ)。始めの名前空間の番号。
    pub group: Global,
    /// 中身を読ませてよいか (PR_GET_DUMPABLE)。
    pub dumpable: bool,
}

impl Credentials {
    /// この資格のスレッドが、権限が `reach` だけ届く `target` を追い始められるか (Linux の `__ptrace_may_access`)。
    ///
    /// # 契約
    /// - 後: ユーザーとグループが同じで相手が読ませてよいか、相手の名前空間の権限があり、かつ権限が届くときだけ真 @test(sake-linux-core ptrace::tests::only_the_same_identity_attaches)
    #[must_use]
    pub const fn may_attach(self, target: Credentials, reach: Reach) -> bool {
        let same = self.user.number() == target.user.number() && self.group.number() == target.group.number() && target.dumpable;
        (same || reach.capable) && reach.covers()
    }
}

#[cfg(test)]
mod tests;
