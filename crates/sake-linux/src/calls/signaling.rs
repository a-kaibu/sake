//! `O_ASYNC` の知らせの送り先の fcntl (`F_SETOWN`・`F_SETOWN_EX`・`F_GETOWN`・`F_GETOWN_EX`・`F_SETSIG`・`F_GETSIG`)。
//!
//! 送り先が居るかは全てのプロセスを知る側が確かめるので、`F_SETOWN` と `F_SETOWN_EX` は [`JobCall::Owner`] にする。

use sake_core::host::{Clock, Console, Control};
use sake_cpu::alu::low32;
use sake_files::Aim;
use sake_files::store::Store;
use sake_linux_core::pidns::Named;
use sake_guestmem::region::Region;

use crate::calls::files::failure;
use crate::calls::{Call, FileCall, JobCall, Service};
use crate::end::state;
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;

const SET_OWNER: u32 = 8;
const OWNER: u32 = 9;
const SET_SIGNAL: u32 = 10;
const SIGNAL: u32 = 11;
const SET_OWNER_EXACT: u32 = 15;
const OWNER_EXACT: u32 = 16;
/// ソケットの `FIOSETOWN` と `SIOCSPGRP` (どちらも `F_SETOWN` と同じ)。
const SET_SOCKET_OWNER: [u32; 2] = [0x8901, 0x8902];
/// 番号を指せるシグナルの数。
const SIGNALS: u32 = 64;

/// `struct f_owner_ex` の種類の番号。
const fn kind(owner: Aim) -> i32 {
    match owner {
        Aim::Thread(_) => 0,
        Aim::Process(_) => 1,
        Aim::Group(_) => 2,
    }
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// `call` が送り先を決める fcntl か、ソケットの送り先を決める ioctl なら、その頼み。
    ///
    /// # 契約
    /// - 拒む: 開いていないか名前だけを開いた記述子は EBADF、読めない番地は EFAULT、`F_SETOWN_EX` の知らない種類は EINVAL、負の番号は ESRCH (`F_SETOWN` の最小の値は EINVAL)
    /// - 後: 送り先と決める利用者。他の呼び出しは `None` @test(asynchronous_signals_match_linux)
    pub(super) fn owning(&mut self, call: Call, arguments: [u64; 6]) -> Result<Option<JobCall>, Failure> {
        let [first, second, third, ..] = arguments;
        let command = low32(second);
        let fd = low32(first).cast_signed();
        let control = matches!(call, Call::Control) && SET_SOCKET_OWNER.contains(&command) && self.disk.files.signals_socket(fd);
        if !control && (!matches!(call, Call::File(FileCall::DescriptorControl)) || !matches!(command, SET_OWNER | SET_OWNER_EXACT)) {
            return Ok(None);
        }
        let opened = self.disk.files.flags_of(fd).map_err(failure)?;
        if opened.access == sake_files::Access::Path {
            return Err(Errno::BadDescriptor.into());
        }
        // (番号は呼んだ側の名前空間のもの。0 は持ち主なし)
        let pids = self.pids.view(self.number);
        let global = |number: u32| if number == 0 { Ok(0) } else { pids.global(Named::new(number)).ok_or(Errno::NoProcess) };
        let owner = if control || command == SET_OWNER {
            // (ioctl は番号を番地の先に置く)
            let wanted = if control {
                let mut number = [0; 4];
                if self.memory.copy_in(third, &mut number)? < number.len() {
                    return Err(Errno::BadAddress.into());
                }
                i32::from_le_bytes(number)
            } else {
                low32(third).cast_signed()
            };
            if wanted == i32::MIN {
                return Err(Errno::Invalid.into());
            }
            if wanted < 0 { Aim::Group(global(wanted.unsigned_abs())?) } else { Aim::Process(global(wanted.cast_unsigned())?) }
        } else {
            let mut record = [0; 8];
            if self.memory.copy_in(third, &mut record)? < record.len() {
                return Err(Errno::BadAddress.into());
            }
            let [a, b, c, d, e, f, g, h] = record;
            let number = u32::try_from(i32::from_le_bytes([e, f, g, h])).map_err(|_| Errno::NoProcess).and_then(global);
            match i32::from_le_bytes([a, b, c, d]) {
                0 => Aim::Thread(number?),
                1 => Aim::Process(number?),
                2 => Aim::Group(number?),
                _ => return Err(Errno::Invalid.into()),
            }
        };
        let by = self.identity().user.number();
        Ok(Some(JobCall::Owner { fd, owner, by }))
    }

    /// ソケットの `FIOGETOWN` と `SIOCGPGRP`: 送り先の番号 (`F_GETOWN` と同じ) を `at` へ書く。
    ///
    /// # 契約
    /// - 拒む: 書けない番地は EFAULT
    /// - 後: グループは負の番号 @test(asynchronous_signals_match_linux)
    pub(super) fn socket_owner(&mut self, fd: i32, at: u64) -> Result<u64, Failure> {
        let signaling = self.disk.files.signaling(fd).map_err(failure)?;
        let seen = self.pids().shown(signaling.owner.number()).number().cast_signed();
        let number = if matches!(signaling.owner, Aim::Group(_)) { seen.saturating_neg() } else { seen };
        if self.memory.copy_out(at, &number.to_le_bytes())? < 4 { Err(Errno::BadAddress.into()) } else { Ok(0) }
    }

    /// 送り先とシグナルを答える fcntl と、`F_SETSIG`。他の命令は `None`。
    ///
    /// # 契約
    /// - 拒む: 番号の大きすぎる `F_SETSIG` は EINVAL、書けない番地は EFAULT
    /// - 後: 送り先とシグナル @test(asynchronous_signals_match_linux)
    pub(super) fn signaling_control(&mut self, fd: i32, command: u32, value: u64) -> Result<Option<u64>, Failure> {
        if !matches!(command, OWNER | SET_SIGNAL | SIGNAL | OWNER_EXACT) {
            return Ok(None);
        }
        if self.disk.files.flags_of(fd).map_err(failure)?.access == sake_files::Access::Path {
            return Err(Errno::BadDescriptor.into());
        }
        let signaling = self.disk.files.signaling(fd).map_err(failure)?;
        let seen = self.pids().shown(signaling.owner.number()).number();
        let answer = match command {
            OWNER => {
                let number = i64::from(seen);
                let shown = if matches!(signaling.owner, Aim::Group(_)) { number.saturating_neg() } else { number };
                shown.cast_unsigned()
            }
            SET_SIGNAL => {
                let number = u8::try_from(low32(value)).ok().filter(|number| u32::from(*number) <= SIGNALS).ok_or(Errno::Invalid)?;
                self.disk.files.set_signal_of(fd, number).map_err(failure)?;
                0
            }
            SIGNAL => signaling.number.into(),
            _ => {
                let number = i32::try_from(seen).map_err(|_| state("送り先の番号"))?;
                let record = [kind(signaling.owner).to_le_bytes(), number.to_le_bytes()].concat();
                if self.memory.copy_out(value, &record)? < record.len() {
                    return Err(Errno::BadAddress.into());
                }
                0
            }
        };
        Ok(Some(answer))
    }
}
