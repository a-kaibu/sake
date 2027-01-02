//! seccomp の通知の記述子への ioctl(2)。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::seccomp::{notice, Adding, Command, Queue, Received, Reply, REPLY_BYTES, NOTICE_BYTES};

use crate::calls::files::failure;
use crate::calls::{Outcome, Service};
use crate::end::{Case, state};
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::{Failure, Waits};

/// 知らせを待つ受け取りの待ち。
const WAITING: Waits = Waits { case: Case::EndlessNotification, done: 0, until: None, input: false, opened: None, queued: 0, reading: None };

/// 別のプロセスの記述子の表に置く記述子 (`SECCOMP_IOCTL_NOTIF_ADDFD`)。呼んだ側のプロセスの記述子は確かめてある。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Injecting {
    /// 通知の記述子の番号。
    pub listener: u64,
    /// 頼み。
    pub adding: Adding,
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 通知の記述子 `listener` への ioctl(2)。
    ///
    /// # 契約
    /// - 拒む: 知らない命令は EINVAL、読み書きできない番地は EFAULT、他は [`Queue`] の通り
    /// - 後: 知らせを受け取るか、答えるか、尋ねるか、記述子を置く頼みを返す @test(seccomp_behaves_like_linux)
    /// - 失敗: 変えうる self.memory, self.listeners — 前の部分を書いた後で断る
    pub(super) fn listener_control(&mut self, listener: u64, command: u32, at: u64) -> Result<Outcome, Failure> {
        let Some(command) = Command::classified(command) else { return Err(Errno::Invalid.into()) };
        let outcome = match command {
            Command::Receive => self.receive_notice(listener, at),
            Command::Send => self.answer_notice(listener, at),
            Command::Valid => self.valid_notice(listener, at),
            Command::SetFlags => {
                self.queue(listener)?.set_flags(at)?;
                Ok(Outcome::Answer(0))
            }
            Command::Add { size } => self.add_descriptor(listener, size, at),
        };
        self.show(listener);
        outcome
    }

    fn queue(&mut self, listener: u64) -> Result<&mut Queue, Failure> {
        Ok(self.listeners.get_mut(listener).ok_or_else(|| state("通知の列が無い"))?)
    }

    /// 通知の記述子の読める・書けるをファイルの層に伝える。
    fn show(&mut self, listener: u64) {
        if let Some(queue) = self.listeners.get_mut(listener) {
            self.disk.files.listener_ready(listener, crate::run::listening(queue));
        }
    }

    /// `at` から `N` バイトを読む。
    fn fetch<const N: usize>(&mut self, at: u64) -> Result<[u8; N], Failure> {
        let mut bytes = [0; N];
        if self.memory.copy_in(at, &mut bytes)? < N {
            return Err(Errno::BadAddress.into());
        }
        Ok(bytes)
    }

    fn receive_notice(&mut self, listener: u64, at: u64) -> Result<Outcome, Failure> {
        if self.fetch::<NOTICE_BYTES>(at)? != [0; NOTICE_BYTES] {
            return Err(Errno::Invalid.into());
        }
        match self.queue(listener)?.receive()? {
            Received::Waits => Err(Failure::Waits(WAITING)),
            Received::Notice { id, thread, data } => {
                let bytes = notice(id, thread, &data);
                if self.memory.copy_out(at, &bytes)? < bytes.len() {
                    self.queue(listener)?.put_back(id);
                    return Err(Errno::BadAddress.into());
                }
                Ok(Outcome::Answer(0))
            }
        }
    }

    fn answer_notice(&mut self, listener: u64, at: u64) -> Result<Outcome, Failure> {
        let (id, reply) = Reply::parsed(self.fetch::<REPLY_BYTES>(at)?)?;
        self.queue(listener)?.answer(id, reply)?;
        Ok(Outcome::Answer(0))
    }

    fn valid_notice(&mut self, listener: u64, at: u64) -> Result<Outcome, Failure> {
        let id = u64::from_le_bytes(self.fetch(at)?);
        if self.queue(listener)?.sent(id).is_err() {
            return Err(Errno::NoEntry.into());
        }
        Ok(Outcome::Answer(0))
    }

    fn add_descriptor(&mut self, listener: u64, size: usize, at: u64) -> Result<Outcome, Failure> {
        Adding::sized(size)?;
        let mut bytes = vec![0; size];
        if self.memory.copy_in(at, &mut bytes)? < size {
            return Err(Errno::BadAddress.into());
        }
        let adding = Adding::parsed(&bytes)?;
        self.disk.files.opened(adding.source.cast_signed()).map_err(failure)?;
        self.queue(listener)?.sent(adding.id)?;
        Ok(Outcome::Inject(Injecting { listener, adding }))
    }
}
