//! pidfd の呼び出し: pidfd_open(2)・pidfd_send_signal(2) と、waitid(2) の `P_PIDFD`。

use sake_linux_core::groups::Recipient;
use sake_linux_core::pidns::{Named, View};
use super::*;
use sake_files::Status;
use crate::calls::files::failure;

/// `PIDFD_NONBLOCK` (`O_NONBLOCK`)。
const NONBLOCKING: u32 = 0o4000;

/// waitid(2) の番号の種類 `P_PIDFD`。
const DESCRIPTOR: u32 = 3;

/// pidfd_open(2)。
///
/// # 契約
/// - 拒む: `PIDFD_NONBLOCK` の他の旗か、0 以下の番号は EINVAL
/// - 後: 番号の確かめは全てのプロセスを持つ側がする @test(processes_behave_like_linux)
pub(super) fn process_descriptor(view: View<'_>, process: u32, flags: u32) -> Result<Outcome, Failure> {
    if flags & !NONBLOCKING != 0 || process.cast_signed() <= 0 {
        return Err(Errno::Invalid.into());
    }
    let process = view.global(Named::new(process)).ok_or(Errno::NoProcess)?;
    Ok(Outcome::OpenProcess { process, nonblocking: flags & NONBLOCKING != 0 })
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// pidfd_send_signal(2)。`information` は `siginfo` の番地。
    ///
    /// # 契約
    /// - 拒む: 旗があれば EINVAL、pidfd でなければ EBADF、`information` を渡すのは扱わない使い方
    /// - 後: kill(2) と同じく指すプロセスへ送る @test(processes_behave_like_linux)
    pub(super) fn signal_descriptor(&self, fd: u32, signal: u32, information: u64, flags: u32) -> Result<Outcome, Failure> {
        if flags != 0 {
            return Err(Errno::Invalid.into());
        }
        let target = self.disk.files.process_of(fd.cast_signed()).map_err(failure)?;
        if information != 0 {
            return Err(Failure::Unsupported(Case::SignalInformation));
        }
        Ok(Outcome::Send(Sending { to: Recipient::Process(target), group: None, signal, directed: false }))
    }

    /// `P_PIDFD` の記述子の指すプロセスと、待たない印があるか。他の種類と、pidfd でない記述子は無し。
    pub(super) fn waited_descriptor(&self, kind: u32, fd: u32) -> (Option<u32>, bool) {
        if kind != DESCRIPTOR {
            return (None, false);
        }
        let fd = fd.cast_signed();
        match (self.disk.files.process_of(fd), self.disk.files.opened(fd)) {
            (Ok(process), Ok(opened)) => (Some(process), opened.status.has(Status::NONBLOCK)),
            (Ok(process), Err(_)) => (Some(process), false),
            (Err(_), _) => (None, false),
        }
    }
}
