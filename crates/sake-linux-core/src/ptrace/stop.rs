//! 追われるスレッドの止まる理由と、追う側への知らせ方。

use crate::signal::Signal;
use crate::signals::Cause;
use super::{Happening, Rewritten};

/// `si_code`: 追われている子が止まった (CLD_TRAPPED)。
const CHILD_TRAPPED: u32 = 4;
/// `si_code`: 子がグループの停止で止まった (CLD_STOPPED)。
const CHILD_STOPPED: u32 = 5;
/// PTRACE_EVENT_STOP の番号。
const EVENT_STOP: u32 = 128;
/// システムコールの停止に付ける印 (PTRACE_O_TRACESYSGOOD)。
const CALL_MARK: u32 = 0x80;

/// 配る前のシグナルが、どこから来たか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// 直前の命令の例外。配るときは、CPU の覚えている例外で枠を作る。
    Instruction(Cause),
    /// 列に残っていたもの。
    Queued(Cause),
}

impl Origin {
    /// 追う側が `info` に書き換えた後の出どころ。
    const fn rewritten(self, info: Rewritten) -> Self {
        Origin::Queued(Cause::Rewritten { info, instruction: matches!(self, Origin::Instruction(_)) })
    }

    /// `siginfo` に書く原因。
    #[must_use]
    pub const fn cause(self) -> Cause {
        match self {
            Origin::Instruction(cause) | Origin::Queued(cause) => cause,
        }
    }
}

/// 止まる理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// システムコールの入り。
    Entry,
    /// システムコールの出。
    Exit,
    /// シグナルを配る前。
    Signal(Signal, Origin),
    /// 止めるシグナルが配られた (グループの停止)。
    Group(Signal),
    /// PTRACE_SEIZE で追っている相手の PTRACE_EVENT_STOP。止めるシグナルならグループの停止、SIGTRAP なら割り込み。
    Event(Signal),
    /// 子の作成や新しいプログラムなどの知らせ。
    Happened(Happening),
}

/// 再開のときに、注ぎ込むシグナルをどうするか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Onward {
    /// 何も配らない。
    Nothing,
    /// このシグナルの動作を行う (停止は知らせ直さない)。
    Deliver(Signal, Origin),
    /// このシグナルをスレッドの列に残す (配る前にもう一度止まる)。
    Queue(Signal, Cause),
}

impl Stop {
    /// `wait4` と `siginfo` の知らせるシグナルの番号。`marked` は PTRACE_O_TRACESYSGOOD。
    ///
    /// # 契約
    /// - 後: システムコールの停止は SIGTRAP (印があれば 0x80 を足す)、他はそのシグナル @test(sake-linux-core ptrace::tests::call_stops_are_marked)
    #[must_use]
    pub fn number(self, marked: bool) -> u32 {
        match self {
            Stop::Entry | Stop::Exit => u32::from(Signal::TRAP.number()) | if marked { CALL_MARK } else { 0 },
            Stop::Happened(..) => u32::from(Signal::TRAP.number()),
            Stop::Signal(signal, _) | Stop::Group(signal) | Stop::Event(signal) => u32::from(signal.number()),
        }
    }

    /// 番号の上に置く出来事の番号。
    const fn event(self) -> u32 {
        match self {
            Stop::Event(_) => EVENT_STOP,
            Stop::Happened(happening) => happening.event().number(),
            Stop::Entry | Stop::Exit | Stop::Signal(..) | Stop::Group(_) => 0,
        }
    }

    /// `wait4` の書く、様子の語。
    ///
    /// # 契約
    /// - 後: 下の 8 ビットが 0x7F で上が番号 @test(sake-linux-core ptrace::tests::call_stops_are_marked)
    #[must_use]
    pub fn word(self, marked: bool) -> u32 {
        self.event() << 16 | self.number(marked) << 8 | 0x7F
    }

    /// SIGCHLD と `waitid` の `si_code` と `si_status`。
    ///
    /// # 契約
    /// - 後: グループの停止は CLD_STOPPED、他は CLD_TRAPPED。状態は番号の下の 7 ビット @test(sake-linux-core ptrace::tests::call_stops_are_marked)
    #[must_use]
    pub fn child(self, marked: bool) -> (u32, u32) {
        let code = match self {
            Stop::Group(_) | Stop::Event(_) => CHILD_STOPPED,
            Stop::Entry | Stop::Exit | Stop::Signal(..) | Stop::Happened(..) => CHILD_TRAPPED,
        };
        // (割り込みの SIGCHLD の状態は、グループの停止が無いので 0)
        let status = match self {
            Stop::Event(signal) if signal == Signal::TRAP => 0,
            Stop::Entry | Stop::Exit | Stop::Signal(..) | Stop::Group(_) | Stop::Event(_) | Stop::Happened(..) => self.number(marked) & !CALL_MARK,
        };
        (code, status)
    }

    /// `waitid` で待った側の受け取る `si_code` と `si_status`。
    ///
    /// # 契約
    /// - 後: どの停止も CLD_TRAPPED で、状態は印も含む番号 @test(sake-linux-core ptrace::tests::call_stops_are_marked)
    #[must_use]
    pub fn waited(self, marked: bool) -> (u32, u32) {
        (CHILD_TRAPPED, self.event() << 8 | self.number(marked))
    }

    /// seccomp の知らせの停止なら、濾過の返した値 (SECCOMP_RET_DATA)。
    ///
    /// # 契約
    /// - 後: seccomp の出来事の停止だけが値を持つ @test(sake-linux-core ptrace::tests::call_stops_are_marked)
    #[must_use]
    pub const fn filtered(self) -> Option<u32> {
        match self {
            Stop::Happened(Happening::Seccomp(data)) => Some(data),
            Stop::Happened(..) | Stop::Entry | Stop::Exit | Stop::Signal(..) | Stop::Group(_) | Stop::Event(_) => None,
        }
    }

    /// PTRACE_GETEVENTMSG の答え。
    ///
    /// # 契約
    /// - 後: システムコールの入りは 1、出は 2、出来事はその番号の値、他は 0 @test(sake-linux-core ptrace::tests::call_stops_are_marked)
    #[must_use]
    pub fn message(self) -> u64 {
        match self {
            Stop::Entry => 1,
            Stop::Exit => 2,
            Stop::Happened(happening) => u64::from(happening.message()),
            Stop::Signal(..) | Stop::Group(_) | Stop::Event(_) => 0,
        }
    }

    /// 番号 `signal` を注ぎ込んで再開したときの扱い。`tracer` は追う側が送ったことを示す原因、`written` は追う側の書いた siginfo。
    pub(super) fn onward(self, signal: Option<Signal>, tracer: Cause, written: Option<Rewritten>) -> Onward {
        let Some(wanted) = signal else { return Onward::Nothing };
        match self {
            // (止めた時と同じシグナルなら、原因も同じ。替えたなら、追う側が送ったことになる)
            // (書き換えていれば、その si_signo が比べる番号になる)
            Stop::Signal(stopped, origin) => {
                Onward::Deliver(wanted, match written {
                    Some(info) if info.signo() == u32::from(wanted.number()) => origin.rewritten(info),
                    None if wanted == stopped => origin,
                    Some(_) | None => Origin::Queued(tracer),
                })
            }
            // (システムコールの停止で注ぎ込むシグナルは、カーネルが送ったものとして残る)
            Stop::Entry | Stop::Exit => Onward::Queue(wanted, Cause::Kernel),
            // (グループの停止からの再開では、番号は使われない)
            // (出来事の停止の番号も使われない)
            Stop::Group(_) | Stop::Event(_) | Stop::Happened(..) => Onward::Nothing,
        }
    }
}
