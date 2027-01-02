//! 端末のジョブ制御: 制御端末にする・手放す、前面のグループ、後ろのグループの読み書き。判断は
//! [`sake_tty_core::Pseudo::check`] と [`sake_files`] の制御端末が決める。

use sake_linux_core::pidns::Named;
use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_files::{Claim, Claimant, Ending};
use sake_guestmem::region::Region;
use sake_num::{Absent, OrAbsent as _};
use sake_tty_core::{Access, Caller, End, Verdict};

use super::Terminal;
use crate::calls::files::failure;
use crate::calls::{JobCall, Outcome, Service};
use crate::end::{Case, Signal};
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::{Failure, Waits};

/// `TIOCSCTTY`。
const CLAIM: u32 = 0x540E;
/// `TIOCGPGRP`。
const FOREGROUND: u32 = 0x540F;
/// `TIOCSPGRP`。
const SET_FOREGROUND: u32 = 0x5410;
/// `TIOCNOTTY`。
const LEAVE: u32 = 0x5422;
/// `TIOCGSID`。
const SESSION: u32 = 0x5429;
/// 端末を読もうとした後ろのグループへのシグナル (`SIGTTIN`)。
const TERMINAL_INPUT: u32 = 21;
/// 端末へ書くか替えようとした後ろのグループへのシグナル (`SIGTTOU`)。
const TERMINAL_OUTPUT: u32 = 22;

/// ジョブ制御の ioctl の番号か。
pub(super) const fn about_jobs(command: u32) -> bool {
    matches!(command, CLAIM | FOREGROUND | SET_FOREGROUND | LEAVE | SESSION)
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 端末 `number` の従属側への `access` を、呼んだプロセスがしてよいか。
    ///
    /// # 契約
    /// - 拒む: 後ろのグループで、シグナルを受けられないか親が居なければ EIO。受けられるなら、グループに送って待つ
    /// - 後: 制御端末でないか前面なら何もしない @test(processes_behave_like_linux)
    pub(super) fn job_check(&mut self, Terminal { number, end }: Terminal, access: Access) -> Result<(), Failure> {
        if end == End::Master || self.disk.files.controlling_terminal() != Some(number) {
            return Ok(());
        }
        let signal = if access == Access::Read { TERMINAL_INPUT } else { TERMINAL_OUTPUT };
        let ignored = Signal::numbered(signal).is_some_and(|signal| self.signals.blocked() & signal.bit() != 0 || self.process.handlers.ignores(signal));
        let caller = Caller { group: self.identity().process_group, deaf: ignored, orphaned: self.process.orphaned };
        let verdict = self.disk.files.terminal_verdict(number, access, caller);
        match verdict {
            Verdict::Allowed => Ok(()),
            Verdict::Refused => Err(Errno::Io.into()),
            Verdict::Signal => {
                self.disk.files.raise_group(caller.group, if access == Access::Read { sake_files::Raise::TtyInput } else { sake_files::Raise::TtyOutput });
                Err(Failure::Waits(Waits { case: Case::ControllingTerminal, done: self.done(), until: None, input: false, opened: None, queued: 0, reading: None }))
            }
        }
    }

    /// 開いた `fd` が、呼んだプロセスの制御端末になる: セッションの長が `O_NOCTTY` なしで従属側を開いたとき。
    ///
    /// # 契約
    /// - 後: どのセッションのものでもない端末だけが、制御端末になる @test(processes_behave_like_linux)
    pub(in crate::calls) fn acquires(&mut self, fd: i32, flags: u32) -> Result<(), Failure> {
        let identity = self.identity();
        if flags & super::NO_CONTROLLING == 0
            && identity.process == identity.session
            && let Some((number, End::Slave)) = self.disk.files.terminal_of(fd).map_err(failure)?
        {
            self.disk.files.adopt_terminal(number, Claimant { session: identity.session, group: identity.process_group }).map_err(failure)?;
        }
        Ok(())
    }

    /// ジョブ制御の ioctl(2)。
    ///
    /// # 契約
    /// - 拒む: 制御端末でなければ ENOTTY、セッションの長でないか他のセッションのものなら EPERM
    /// - 後: Linux の通り @test(processes_behave_like_linux)
    pub(super) fn job_control(&mut self, fd: i32, terminal: Terminal, command: u32, at: u64) -> Result<Outcome, Failure> {
        let Terminal { number, end } = terminal;
        let identity = self.identity();
        let held = self.disk.files.controlling_terminal() == Some(number);
        let controlling = self.disk.files.terminal_controlling(number);
        let value = match command {
            CLAIM => {
                let privileged = identity.superuser();
                let readable = self.disk.files.opened(fd).map_err(failure)?.access.reads();
                if identity.process != identity.session || !readable && !privileged {
                    return Err(Errno::NotPermitted.into());
                }
                let claim = if at == 1 && privileged { Claim::Steal } else { Claim::Gently };
                self.disk.files.claim_terminal(number, Claimant { session: identity.session, group: identity.process_group }, claim).map_err(failure)?;
                return Ok(Outcome::Answer(0));
            }
            LEAVE => {
                // (元側は、制御端末ではない)
                if !held || end == End::Master {
                    return Err(Errno::NotTerminal.into());
                }
                if identity.process == identity.session {
                    self.disk.files.disband_terminal(Ending::Released);
                } else {
                    self.disk.files.leave_terminal();
                }
                return Ok(Outcome::Answer(0));
            }
            SET_FOREGROUND => {
                self.job_check(terminal, Access::Change)?;
                if !held {
                    return Err(Errno::NotTerminal.into());
                }
                let mut given = [0; 4];
                if self.memory.copy_in(at, &mut given)? < given.len() {
                    return Err(Errno::BadAddress.into());
                }
                let group = u32::from_le_bytes(given);
                if group.cast_signed() < 0 {
                    return Err(Errno::Invalid.into());
                }
                let group = self.pids().global(Named::new(group)).ok_or(Errno::NoProcess)?;
                return Ok(Outcome::Jobs(JobCall::Foreground { number, group }));
            }
            FOREGROUND => {
                if end == End::Slave && !held {
                    return Err(Errno::NotTerminal.into());
                }
                self.pids().shown(controlling.map(|controlling| controlling.foreground).absent(Absent::Unset, 0)).number()
            }
            _ => {
                if end == End::Slave && !held {
                    return Err(Errno::NotTerminal.into());
                }
                self.pids().shown(controlling.ok_or(Errno::NotTerminal)?.session).number()
            }
        };
        if self.memory.copy_out(at, &value.to_le_bytes())? < 4 { Err(Errno::BadAddress.into()) } else { Ok(Outcome::Answer(0)) }
    }
}
