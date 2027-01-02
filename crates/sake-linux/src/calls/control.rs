//! ioctl(2) と fcntl(2)。

use sake_num::{Absent, OrAbsent as _};
use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_files::{Access, Kind, Shown, Status, Device, Opened};
use sake_guestmem::region::Region;

use sake_linux_core::interface;
use sake_linux_core::ioctl::{cloning, for_a_device};
use crate::abi::Abi;
use crate::calls::{Outcome, Service};
use crate::calls::terminal::Terminal;
use crate::calls::files::{APPEND, ASYNC, DIRECT, NONBLOCK, NOATIME, STATUS, failure, shown, status};
use crate::disk::Port;
use crate::end::{Case, state};
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;

/// パイプの入れ物の大きさ (F_GETPIPE_SZ)。
const PIPE_SIZE: u32 = 65536;

/// 命令 `command` が、`abi` の fcntl にあるか。64 ビットの位置の鍵 (F_GETLK64 から F_SETLKW64 まで) は、32 ビットのプロセスだけにある。
const fn known(abi: Abi, command: u32) -> bool {
    matches!(abi, Abi::I386) && matches!(command, 12..=14) || matches!(command, 5..=11 | 15..=17 | 36..=38 | 1024..=1027 | 1031..=1038)
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// ioctl(2)。
    ///
    /// # 契約
    /// - 拒む: 開いていない記述子なら EBADF、端末への命令なら ENOTTY、触れられない番地なら EFAULT。標準の入出力に届いている長さ・待たない読み書き・知らせと、他の命令は扱わない使い方
    /// - 後: exec で閉じる印を変えるか、待たない印を変えるか、読める長さを `at` へ書く @test(startup_calls_match_linux) @test(files_match_linux)
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    #[flux_rs::spec(fn(&mut Self, u32, u32, u64) -> Result<Outcome, Failure>)]
    pub(super) fn device_control(&mut self, descriptor: u32, command: u32, at: u64) -> Result<Outcome, Failure> {
        let fd = descriptor.cast_signed();
        self.disk.files.opened(fd).map_err(failure)?;
        // (FS_IOC_FIEMAP はどの記述子でも、置き場所の分かるファイルシステムだけが答える。sake の置き場所はどれも答えない)
        if command == 0xC020_660B {
            return Err(Errno::NotSupported.into());
        }
        // (FIONCLEX・FIOCLEX・FIONBIO・FIOASYNC はどの記述子でも同じ)
        if !matches!(command, 0x5421 | 0x5450..=0x5452)
            && let Ok(listener) = self.disk.files.listener_of(fd)
        {
            return self.listener_control(listener, command, at);
        }
        if let Some((number, end)) = self.disk.files.terminal_of(fd).map_err(failure)?
            && !matches!(command, 0x5421 | 0x5450..=0x5452)
        {
            return self.terminal_control(fd, Terminal { number, end }, command, at);
        }
        self.other_control(descriptor, command, at).map(Outcome::Answer)
    }

    /// 端末でないものへの ioctl(2)。
    fn other_control(&mut self, descriptor: u32, command: u32, at: u64) -> Result<u64, Failure> {
        let fd = descriptor.cast_signed();
        let outside = self.disk.port(descriptor).map_err(failure)?.is_some();
        let random = !outside && matches!(self.disk.files.device(fd), Ok(Some(Device::Random | Device::Urandom)));
        if let Some(asked) = interface::command(command) {
            return if random { Err(Errno::Invalid.into()) } else { self.interface_request(fd, asked, at) };
        }
        if let Some(of) = self.disk.files.namespace_of(fd).map_err(failure)?
            && !matches!(command, 0x5450 | 0x5451 | 0x541B | 0x5421 | 0x5452)
        {
            return self.namespace_control(command, of, at);
        }
        if let Some(asked) = cloning(command) {
            return self.clone_contents(fd, asked, at);
        }
        match command {
            // FIOGETOWN、SIOCGPGRP。
            0x8903 | 0x8904 if self.disk.files.signals_socket(fd) => self.socket_owner(fd, at),
            // (乱数の装置は、記述子と旗の命令の他の端末の命令の組を、知らない命令として断る)
            0x5401..=0x5420 | 0x5422..=0x544F | 0x5452..=0x545F if random => Err(Errno::Invalid.into()),
            // (どの装置でもないので、装置の命令は知らない命令)
            _ if for_a_device(command) => Err(if random { Errno::Invalid } else { Errno::NotTerminal }.into()),
            // FIONCLEX、FIOCLEX。
            0x5450 | 0x5451 => {
                self.disk.files.set_close_on_exec(fd, command == 0x5451).map_err(failure)?;
                Ok(0)
            }
            // FIONREAD。
            0x541B if let Some(queued) = self.queued_notices(fd) => {
                let queued = u32::try_from(queued).map_err(|_| state("知らせの長さ"))?;
                if self.memory.copy_out(at, &queued.to_le_bytes())? < 4 { Err(Errno::BadAddress.into()) } else { Ok(0) }
            }
            0x541B if !outside => {
                // (待ち受けるソケットには、読める内容の量が無い)
                if self.disk.files.listening(fd) {
                    return Err(Errno::Invalid.into());
                }
                let waiting = match self.disk.files.stat_open(fd).map_err(failure)? {
                    Shown::Node(stat) if stat.kind == Kind::File => {
                        let at = self.disk.files.position(fd).map_err(failure)?;
                        i64::try_from(stat.size).map_err(|_| state("ファイルの大きさ"))?.wrapping_sub(at)
                    }
                    Shown::Node(stat) if stat.kind == Kind::Fifo => i64::try_from(self.disk.files.queued(fd).ok_or_else(|| state("名前つきパイプ"))?).map_err(|_| state("パイプの長さ"))?,
                    Shown::Node(_) | Shown::Anonymous | Shown::Ring { .. } => return Err(Errno::NotTerminal.into()),
                    Shown::Pipe { waiting, .. } => i64::try_from(waiting).map_err(|_| state("パイプの長さ"))?,
                    Shown::Outside(_) => return Err(state("外の口").into()),
                    // (繋がっていなければ、待っている内容は無い)
                    Shown::Socket { .. } => i64::try_from(self.disk.files.queued(fd).absent(Absent::NotFound, 0)).map_err(|_| state("ソケットの内容の長さ"))?,
                };
                let [b0, b1, b2, b3, ..] = waiting.to_le_bytes();
                if self.memory.copy_out(at, &[b0, b1, b2, b3])? < 4 { Err(Errno::BadAddress.into()) } else { Ok(0) }
            }
            // TIOCOUTQ: ソケットは、送り終えていない長さを答える。
            0x5411 if matches!(self.disk.files.stat_open(fd).map_err(failure)?, Shown::Socket { .. }) => {
                let unsent = u32::try_from(self.disk.files.unsent(fd).map_err(failure)?).map_err(|_| state("送っていない長さ"))?;
                if self.memory.copy_out(at, &unsent.to_le_bytes())? < 4 { Err(Errno::BadAddress.into()) } else { Ok(0) }
            }
            // FIONBIO。
            0x5421 if !outside => {
                let mut on = [0; 4];
                if self.memory.copy_in(at, &mut on)? < on.len() {
                    return Err(Errno::BadAddress.into());
                }
                let before = self.disk.files.opened(fd).map_err(failure)?.status;
                let after = if on == [0; 4] { before.without(Status::NONBLOCK) } else { before.with(Status::NONBLOCK) };
                self.disk.files.set_status(fd, after).map_err(failure)?;
                Ok(0)
            }
            // FIOASYNC。知らせを送れないファイルは、印を替える頼みだけを断る。
            0x5452 if !outside => self.asynchronous(fd, at),
            0x541B | 0x5421 | 0x5452 => Err(Failure::Unsupported(Case::PipeControl)),
            // 端末の命令の組 (TCGETS から)。
            0x5401..=0x545F => Err(Errno::NotTerminal.into()),
            _ => Err(Failure::Unsupported(Case::PipeControl)),
        }
    }

    /// `ioctl(FIOASYNC)`: `at` の値で `O_ASYNC` を付け外しする。
    fn asynchronous(&mut self, fd: i32, at: u64) -> Result<u64, Failure> {
        let mut on = [0; 4];
        if self.memory.copy_in(at, &mut on)? < on.len() {
            return Err(Errno::BadAddress.into());
        }
        let on = on != [0; 4];
        let before = self.disk.files.opened(fd).map_err(failure)?.status;
        let notifying = match self.disk.files.stat_open(fd).map_err(failure)? {
            Shown::Node(stat) => stat.kind == Kind::Fifo,
            Shown::Pipe { .. } => true,
            Shown::Socket { .. } if self.disk.files.signals_socket(fd) => true,
            Shown::Socket { .. } => return Err(Failure::Unsupported(Case::PipeControl)),
            Shown::Outside(_) | Shown::Anonymous | Shown::Ring { .. } => false,
        };
        if on == before.has(Status::ASYNC) {
            return Ok(0);
        }
        if !notifying {
            return Err(Errno::NotTerminal.into());
        }
        let after = if on { before.with(Status::ASYNC) } else { before.without(Status::ASYNC) };
        self.disk.files.set_status(fd, after).map_err(failure)?;
        Ok(0)
    }

    /// fcntl(2)・fcntl64(2)。
    ///
    /// # 契約
    /// - 拒む: 開いていない記述子なら EBADF、使えない番号か無い命令なら EINVAL、空きが無ければ EMFILE。鍵・持ち主・知らせなどの命令と、扱わない旗への変更は扱わない使い方
    /// - 後: 記述子の写し、exec で閉じる印、開いたときの向きと旗、パイプの大きさを、頼まれた通りに答えるか変える @test(files_match_linux)
    #[flux_rs::spec(fn(&mut Self, i32, u32, u32) -> Result<u64, Failure>)]
    pub(super) fn descriptor_control(&mut self, fd: i32, command: u32, value: u32) -> Result<u64, Failure> {
        let opened = self.disk.files.flags_of(fd).map_err(failure)?;
        // (名前の指す所だけを開いた記述子は、記述子と旗を見る命令しか受けない)
        if opened.access == Access::Path && !matches!(command, 0..=3 | 1030) {
            return Err(Errno::BadDescriptor.into());
        }
        match command {
            // F_DUPFD、F_DUPFD_CLOEXEC。
            0 | 1030 => self.disk.files.duplicate(fd, value.cast_signed().., command == 1030).map(shown).map_err(failure),
            // F_GETFD、F_SETFD。
            1 => self.disk.files.closes_on_exec(fd).map(u64::from).map_err(failure),
            2 => {
                self.disk.files.set_close_on_exec(fd, value & 1 != 0).map_err(failure)?;
                Ok(0)
            }
            // F_GETFL。
            3 => Ok(status_word(self.abi, opened).into()),
            // F_SETFL。
            4 => {
                let value = self.abi.open_flags(value);
                // (知らせを送れるのは、パイプと端末とソケット。他のファイルの `O_ASYNC` は Linux も黙って落とす)
                // (`signals` は、知らせを送るはずだが sake では送れないもの)
                let (notifying, signals, foreign) = match self.disk.files.stat_open(fd).map_err(failure)? {
                    Shown::Node(stat) => (stat.kind == Kind::Fifo, false, stat.owner.user != self.identity().user.number()),
                    Shown::Pipe { .. } => (true, false, false),
                    Shown::Socket { .. } if self.disk.files.signals_socket(fd) => (true, false, false),
                    Shown::Outside(_) | Shown::Socket { .. } => (false, true, false),
                    Shown::Anonymous | Shown::Ring { .. } => (false, false, false),
                };
                let terminal = self.disk.files.terminal_of(fd).map_err(failure)?.is_some();
                // (ホストへの出力は待たせないので、待たない印を付けても書き込みは変わらない。入力には、届いていないことがある)
                let input = matches!(self.disk.port(fd.cast_unsigned()).map_err(failure)?, Some(Port::Input));
                let strange = value & DIRECT != 0 || ((signals || terminal) && value & ASYNC != 0) || (input && value & (NONBLOCK | NOATIME) != 0);
                if strange {
                    return Err(Failure::Unsupported(Case::OpenFlags));
                }
                // (ホストの口には、待たない印などを今まで通り扱わない)
                let value = if notifying { value } else { value & !ASYNC };
                // (読んだ時刻を残さない印は、持ち主だけが付けられる)
                if foreign && value & NOATIME != 0 && !opened.status.has(Status::QUIET) {
                    return Err(Errno::NotPermitted.into());
                }
                let kept = opened.status.without(Status::APPEND).without(Status::NONBLOCK).without(Status::QUIET).without(Status::ASYNC);
                self.disk.files.set_status(fd, kept.with(status(value & (APPEND | NONBLOCK | NOATIME | ASYNC)))).map_err(failure)?;
                Ok(0)
            }
            // F_GETPIPE_SZ。
            1032 => match self.disk.files.stat_open(fd).map_err(failure)? {
                Shown::Node(stat) if stat.kind == Kind::Fifo => Ok(PIPE_SIZE.into()),
                Shown::Node(_) | Shown::Socket { .. } | Shown::Anonymous | Shown::Ring { .. } => Err(Errno::BadDescriptor.into()),
                Shown::Pipe { .. } | Shown::Outside(_) => Ok(PIPE_SIZE.into()),
            },
            other if known(self.abi, other) => Err(Failure::Unsupported(Case::DescriptorControl)),
            _ => Err(Errno::Invalid.into()),
        }
    }
}

/// `F_GETFL` の答え。開いた向きと状態の旗と、覚えた旗を、`abi` の値で。
pub(crate) fn status_word(abi: Abi, opened: Opened) -> u32 {
    let access = match opened.access {
        Access::Read | Access::Path => 0,
        Access::Write => 1,
        Access::ReadWrite => 2,
    };
    let mut flags = 0;
    for (bits, one) in STATUS {
        if opened.status.has(one) {
            flags |= bits;
        }
    }
    abi.open_flags(access | flags | opened.kept)
}
