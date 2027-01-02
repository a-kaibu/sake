//! 制御端末: どのプロセスがどの端末を持つかと、端末の起こすシグナル。端末はセッションと前面のグループを覚え
//! ([`Controlling`])、プロセスは持っている端末の番号と、そのときのセッションを覚える。子は写して持ち、
//! `setsid` で捨てる。端末のセッションが変われば、持っていないのと同じ。

use sake_num::{Absent, OrAbsent as _};
use sake_tty_core::{Access as Use, Caller, Controlling, Verdict};

use crate::store::Store;
use crate::table::Target;
use crate::tree::NodeId;
use crate::{Answer, Files, Process, Refusal};

/// 端末がプロセスグループに送るシグナル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Raise {
    /// `SIGHUP`。
    Hangup,
    /// `SIGCONT`。
    Continue,
    /// `SIGINT`。
    Interrupt,
    /// `SIGQUIT`。
    Quit,
    /// `SIGTSTP`。
    Suspend,
    /// `SIGWINCH`。
    Window,
    /// `SIGTTIN`。
    TtyInput,
    /// `SIGTTOU`。
    TtyOutput,
    /// `O_ASYNC` の開いたものの用意ができた。
    Ready {
        /// `F_SETSIG` のシグナル。0 は既定。
        number: u8,
        /// できた用意。
        ready: Waking,
        /// `O_ASYNC` を付けた記述子。
        fd: i32,
        /// 持ち主を決めた利用者。
        by: u32,
        /// このソケットを読んで待っているスレッドがある間は、送らない。
        held: Option<u64>,
    },
}

/// 知らせる用意。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Waking {
    /// 読める。
    Input,
    /// 書ける。
    Output,
    /// 相手が閉じた。
    Hangup,
    /// 誤りが届いた。
    Error,
}

/// シグナルを送る相手。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aim {
    /// プロセスグループ。
    Group(u32),
    /// プロセス (セッションの長)。
    Process(u32),
    /// スレッド。
    Thread(u32),
}

impl Aim {
    /// 相手の番号。
    ///
    /// # 契約
    /// - 後: グループかプロセスかスレッドの番号 @test(asynchronous_signals_match_linux)
    #[must_use]
    pub const fn number(self) -> u32 {
        match self {
            Aim::Group(number) | Aim::Process(number) | Aim::Thread(number) => number,
        }
    }
}

/// 端末の起こした、まだ配っていないシグナル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Raised {
    /// 相手。
    pub aim: Aim,
    /// シグナル。
    pub signal: Raise,
}

/// 端末を制御端末にする者。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Claimant {
    /// セッション。
    pub session: u32,
    /// プロセスグループ。
    pub group: u32,
}

/// セッションの長が端末を手放すわけ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    /// `TIOCNOTTY`。
    Released,
    /// 長が終わる。
    Exited,
}

/// 端末の前面のグループの替え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Handover {
    /// 端末の番号。
    pub number: u32,
    /// 前面にするグループ。
    pub group: u32,
}

/// 他のセッションの端末の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Claim {
    /// 奪わない。
    Gently,
    /// 奪う (`TIOCSCTTY` の引数が 1 で、特権がある)。
    Steal,
}

impl<S: Store> Files<S> {
    /// 端末の起こしたシグナルを取り出す。
    pub fn take_raised(&mut self) -> Vec<Raised> {
        std::mem::take(&mut self.table.raised)
    }

    /// 今のプロセスの制御端末の番号。
    ///
    /// # 契約
    /// - 後: 端末がまだ同じセッションのもののときだけ @test(sake-files terminal::tests::sessions_hold_their_terminal)
    #[must_use]
    pub fn controlling_terminal(&self) -> Option<u32> {
        let (number, session) = self.own.terminal?;
        let controlling = self.table.terminals.get(&number)?.pseudo.controlling()?;
        (controlling.session == session).then_some(number)
    }

    /// プロセス `process` (終わって受け取られていないものも) の制御端末の番号と、その端末のセッションと前面のグループ。
    ///
    /// # 契約
    /// - 後: 居なければ `None` @test(sake-files terminal::tests::sessions_hold_their_terminal)
    #[must_use]
    pub fn terminal_of_process(&self, process: Process) -> Option<(u32, Controlling)> {
        let (number, session) = self.terminal_held_by(process)?;
        let controlling = self.terminal_controlling(number)?;
        (controlling.session == session).then_some((number, controlling))
    }

    /// 端末 `number` を制御端末にしているセッションと前面のグループ。
    #[must_use]
    pub fn terminal_controlling(&self, number: u32) -> Option<Controlling> {
        self.table.terminals.get(&number)?.pseudo.controlling()
    }

    /// 端末 `number` の前面のグループを `group` にする。制御端末でなければ何もしない。
    pub fn set_foreground(&mut self, Handover { number, group }: Handover) {
        if let Some(terminal) = self.table.terminals.get_mut(&number)
            && let Some(controlling) = terminal.pseudo.controlling()
        {
            terminal.pseudo.set_controlling(Some(Controlling { foreground: group, ..controlling }));
        }
    }

    /// 端末 `number` の前面のグループに `signal` を送る。
    pub fn raise_foreground(&mut self, number: u32, signal: Raise) {
        if let Some(controlling) = self.terminal_controlling(number) {
            self.table.raised.push(Raised { aim: Aim::Group(controlling.foreground), signal });
        }
    }

    /// プロセスグループ `group` に `signal` を送る。
    pub fn raise_group(&mut self, group: u32, signal: Raise) {
        self.table.raised.push(Raised { aim: Aim::Group(group), signal });
    }

    /// 端末 `number` で `caller` が `access` をしてよいかの答え。無い端末は、してよい。
    #[must_use]
    pub fn terminal_verdict(&self, number: u32, access: Use, caller: Caller) -> Verdict {
        self.table.terminals.get(&number).map(|terminal| terminal.pseudo.check(access, caller)).absent(Absent::NotFound, Verdict::Allowed)
    }

    /// 端末 `number` を、セッションの長である今のプロセスの制御端末にする (`TIOCSCTTY`)。
    ///
    /// # 契約
    /// - 拒む: 別の端末を持つか、他のセッションの端末を奪わなければ `Refusal::NotPermitted`
    /// - 後: 端末は `claimant` のもの @test(sake-files terminal::tests::sessions_hold_their_terminal)
    pub fn claim_terminal(&mut self, number: u32, claimant: Claimant, claim: Claim) -> Answer<()> {
        let held = self.controlling_terminal();
        if held == Some(number) {
            return Ok(());
        }
        let others = self.terminal_controlling(number).is_some_and(|controlling| controlling.session != claimant.session);
        if held.is_some() || others && claim == Claim::Gently {
            return Err(Refusal::NotPermitted.into());
        }
        self.take_terminal(number, claimant)
    }

    /// セッションの長が制御端末を持たずに従属側を開いた。どのセッションのものでもなければ、制御端末にする。
    ///
    /// # 契約
    /// - 後: 他のセッションの端末と、端末を持つプロセスは変わらない @test(sake-files terminal::tests::sessions_hold_their_terminal)
    pub fn adopt_terminal(&mut self, number: u32, claimant: Claimant) -> Answer<()> {
        if self.controlling_terminal().is_some() || self.terminal_controlling(number).is_some() {
            return Ok(());
        }
        self.take_terminal(number, claimant)
    }

    fn take_terminal(&mut self, number: u32, Claimant { session, group }: Claimant) -> Answer<()> {
        self.table.terminal_mut(number)?.pseudo.set_controlling(Some(Controlling { session, foreground: group }));
        self.own.terminal = Some((number, session));
        Ok(())
    }

    /// 今のプロセスが制御端末を手放す (`TIOCNOTTY`、`setsid`)。
    pub const fn leave_terminal(&mut self) {
        self.own.terminal = None;
    }

    /// セッションの長が端末を手放すか終わる: 端末は誰のものでもなくなり、前面のグループに SIGHUP を送る。手放すときは SIGCONT も送る。
    ///
    /// # 契約
    /// - 後: 同じセッションのどのプロセスも端末を持たない @test(sake-files terminal::tests::sessions_hold_their_terminal)
    pub fn disband_terminal(&mut self, ending: Ending) {
        let Some(number) = self.controlling_terminal() else { return };
        self.raise_foreground(number, Raise::Hangup);
        if ending == Ending::Released {
            self.raise_foreground(number, Raise::Continue);
        }
        if let Some(terminal) = self.table.terminals.get_mut(&number) {
            terminal.pseudo.set_controlling(None);
        }
        self.own.terminal = None;
    }

    /// `/dev/tty` (節 `node`) を開く: 制御端末の従属側。
    pub(crate) fn join_controlling(&mut self, node: NodeId) -> Answer<Target> {
        let number = self.controlling_terminal().ok_or(Refusal::NoControllingTerminal)?;
        self.join_terminal(node, number)
    }
}
