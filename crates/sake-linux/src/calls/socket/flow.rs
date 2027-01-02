//! つながった `AF_UNIX` の流れへの送り。相手の列に入り切らなければ、残りを待つ。

use super::*;
use sake_mem::guest::len64;
use sake_num::Absent;
use sake_files::Refusal;
use sake_linux_core::errno::Errno;
use sake_linux_core::socket::Message;
use crate::calls::files::failure;
use crate::calls::transfer::Gathered;
use crate::end::state;

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 組のソケットへ、集めた内容を `piece` バイトの塊で送る。
    ///
    /// # 契約
    /// - 拒む: 送る向きが閉じていれば EPIPE (旗が無ければ SIGPIPE)、一つ目の塊も読めなければ EFAULT、一杯で待たなければ EAGAIN
    /// - 後: 送った長さ。読めない番地に当たった塊は送らない @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.disk — SIGPIPE を送るか、途中まで送って待つ
    #[flux_rs::spec(fn(&mut Self, i32, Gathered, usize, Message) -> Result<u64, Failure>)]
    pub(in crate::calls) fn send_pieces(&mut self, fd: i32, gathered: Gathered, piece: usize, message: Message) -> Result<u64, Failure> {
        let data = self.sendable(fd, gathered, piece, message.quiet)?;
        self.send_flow(fd, &data, &[], message)
    }

    /// `data` のうち、待つ前に送った分の後ろを送る。`fds` は始めの塊に添えて渡す記述子。
    ///
    /// # 契約
    /// - 拒む: [`Service::send_pieces`] と同じ。一部を送った後で相手が受けなくなれば、送った長さ
    /// - 後: 送った長さ。待たない印か旗があれば入った分、無ければ全てが入るまで待つ @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.disk — SIGPIPE を送るか、途中まで送って待つ
    #[flux_rs::spec(fn(&mut Self, i32, &[u8], &[i32], Message) -> Result<u64, Failure>)]
    pub(super) fn send_flow(&mut self, fd: i32, data: &[u8], fds: &[i32], message: Message) -> Result<u64, Failure> {
        let sent = usize::try_from(self.done()).map_err(|_| state("送った長さ"))?;
        let rest = data.get(sent..).absent(Absent::PastEnd, &[]);
        let answer = if sent == 0 && !fds.is_empty() { self.disk.files.send_carrying(fd, rest, fds) } else { self.disk.files.socket_send(fd, rest) };
        let now = match answer {
            Ok(now) => now,
            Err(sake_files::Failure::Refused(Refusal::WouldBlock)) => 0,
            Err(sake_files::Failure::Refused(Refusal::NoReader)) if sent > 0 => return Ok(len64(sent)),
            Err(sake_files::Failure::Refused(Refusal::NoReader)) if message.quiet => return Err(Errno::NoReader.into()),
            Err(sake_files::Failure::Refused(Refusal::NoReader)) => return Err(self.unread()),
            Err(other) => return Err(failure(other)),
        };
        let total = len64(sent.saturating_add(now));
        if now >= rest.len() {
            return Ok(total);
        }
        let refused = if message.nonblocking { Errno::Again.into() } else { self.blocked(fd, total)? };
        match refused {
            Failure::Errno(_) if total > 0 => Ok(total),
            other @ (Failure::Errno(_) | Failure::Waits(_) | Failure::Unsupported(_) | Failure::End(_) | Failure::Killed(_)) => Err(other),
        }
    }

    /// 集めた内容のうち、流れのソケット `fd` へ送るもの。読めない番地に当たった塊は送らない。
    pub(super) fn sendable(&mut self, fd: i32, gathered: Gathered, piece: usize, quiet: bool) -> Result<Vec<u8>, Failure> {
        let Gathered { mut data, whole } = gathered;
        // (相手が受けないことは、内容を読むより先に分かる)
        self.send(fd, &[], quiet)?;
        if !whole {
            data.truncate(data.len().checked_div(piece).absent(Absent::Empty, 0).saturating_mul(piece));
            if data.is_empty() {
                return Err(Errno::BadAddress.into());
            }
        }
        Ok(data)
    }
}
