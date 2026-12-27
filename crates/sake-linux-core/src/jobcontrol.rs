//! ジョブ制御: 止まる・続くと、親へまだ知らせていない変化。

use crate::signal::Signal;

/// `waitid` の `si_code`: 子が止まった (CLD_STOPPED)。
const CHILD_STOPPED: u32 = 5;
/// `waitid` の `si_code`: 子が続いた (CLD_CONTINUED)。
const CHILD_CONTINUED: u32 = 6;

/// 親に知らせる変化。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// このシグナルで止まった。
    Stopped(Signal),
    /// 止まっていたのが続いた。
    Continued,
}

impl Change {
    /// `wait4` の書く、様子の語。
    ///
    /// # 契約
    /// - 後: 止まったものは下の 8 ビットが 0x7F で上が番号、続いたものは 0xFFFF @test(sake-linux-core jobcontrol::tests::changes_are_told_apart)
    #[must_use]
    pub fn word(self) -> u32 {
        match self {
            Change::Stopped(signal) => u32::from(signal.number()) << 8 | 0x7F,
            Change::Continued => 0xFFFF,
        }
    }

    /// SIGCHLD と `waitid` の `si_code` と `si_status`。
    ///
    /// # 契約
    /// - 後: 止まったものは (5, 番号)、続いたものは (6, SIGCONT) @test(sake-linux-core jobcontrol::tests::changes_are_told_apart)
    #[must_use]
    pub fn child(self) -> (u32, u32) {
        match self {
            Change::Stopped(signal) => (CHILD_STOPPED, signal.number().into()),
            Change::Continued => (CHILD_CONTINUED, Signal::CONTINUE.number().into()),
        }
    }
}

/// プロセス一つのジョブ制御の様子。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Job {
    stopped: Option<Signal>,
    unreported: Option<Change>,
}

/// 知らせる変化の頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// 停止を知らせる。
    pub stops: bool,
    /// 再開を知らせる。
    pub continues: bool,
}

impl Job {
    /// 止めているシグナル。進めるなら `None`。
    #[must_use]
    pub const fn halted(self) -> Option<Signal> {
        self.stopped
    }

    /// `signal` で止める。止まっていなかったか。
    ///
    /// # 契約
    /// - 後: 止まる。新しく止まったときだけ、止まったことを知らせる @test(sake-linux-core jobcontrol::tests::each_change_is_told_once)
    pub const fn stop(&mut self, signal: Signal) -> bool {
        if self.stopped.is_some() {
            return false;
        }
        (self.stopped, self.unreported) = (Some(signal), Some(Change::Stopped(signal)));
        true
    }

    /// 続ける。止まっていたか。
    ///
    /// # 契約
    /// - 後: 進める。止まっていたときだけ、続いたことを知らせる (知らせていない停止は消える) @test(sake-linux-core jobcontrol::tests::each_change_is_told_once)
    pub const fn resume(&mut self) -> bool {
        if self.stopped.take().is_none() {
            return false;
        }
        self.unreported = Some(Change::Continued);
        true
    }

    /// まだ知らせていない変化のうち、`asked` の頼むもの。
    ///
    /// # 契約
    /// - 後: 停止は `stops`、再開は `continues` のときだけ @test(sake-linux-core jobcontrol::tests::each_change_is_told_once)
    #[must_use]
    pub const fn unreported(self, asked: Asked) -> Option<Change> {
        match self.unreported {
            Some(Change::Stopped(signal)) if asked.stops => Some(Change::Stopped(signal)),
            Some(Change::Continued) if asked.continues => Some(Change::Continued),
            Some(Change::Stopped(_) | Change::Continued) | None => None,
        }
    }

    /// 変化を知らせ終えた。
    ///
    /// # 契約
    /// - 後: 知らせる変化は無い。止まっているかは変わらない @test(sake-linux-core jobcontrol::tests::each_change_is_told_once)
    pub const fn reported(&mut self) {
        self.unreported = None;
    }
}

#[cfg(test)]
mod tests;
