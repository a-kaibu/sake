//! `MSG_WAITALL` の受け: 頼んだ長さが揃うまで受けを続ける。

use super::*;
use sake_files::Carried;
use sake_linux_core::socket::Message;

/// `pieces` の始めの `done` バイトを除いた残り。
fn after(pieces: &[Piece], done: u64) -> Vec<Piece> {
    let mut left = done;
    let mut rest = Vec::new();
    for &(start, length) in pieces {
        let skipped = left.min(length);
        left = left.saturating_sub(skipped);
        if skipped < length {
            rest.push((start.wrapping_add(skipped), length.saturating_sub(skipped)));
        }
    }
    rest
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// `receive` で流れから `pieces` へ受ける。`MSG_WAITALL` なら、揃うか終わりになるまで待って受け続ける。
    ///
    /// # 契約
    /// - 拒む: 覗きながら全てを待つのは扱わない使い方。何も受けていなければ `receive` の理由
    /// - 後: 受けた長さの合計。待つときは受けた長さを持つ @test(uring::rings_receive_everything_like_linux)
    pub(super) fn receive_all(&mut self, fd: i32, pieces: &[Piece], message: Message, receive: impl FnOnce(&mut Self, &[Piece]) -> Result<(u64, Carried), Failure>) -> Result<(u64, Carried), Failure> {
        if !message.wait_all || message.nonblocking {
            return receive(self, pieces);
        }
        if message.peek {
            return Err(Failure::Unsupported(Case::SocketOperation));
        }
        let done = self.done();
        let asked = total(pieces);
        let rest = after(pieces, done);
        match receive(self, &rest) {
            Ok((got, carried)) => {
                let received = done.saturating_add(got);
                // (終わりと、記述子を添えた内容は、そこまでが答え)
                if got == 0 || received >= asked || !carried.is_empty() {
                    return Ok((received, carried));
                }
                match self.blocked_receiving(fd, received)? {
                    Failure::Errno(_) => Ok((received, carried)),
                    other @ (Failure::Waits(_) | Failure::Unsupported(_) | Failure::End(_) | Failure::Killed(_)) => {
                        self.disk.files.release(carried).map_err(crate::calls::files::failure)?;
                        Err(other)
                    }
                }
            }
            Err(Failure::Waits(waits)) => Err(Failure::Waits(Waits { done, ..waits })),
            Err(Failure::Errno(_)) if done > 0 => Ok((done, Carried::default())),
            Err(other) => Err(other),
        }
    }

    /// `AF_INET` の流れから受ける。`MSG_WAITALL` は [`Service::receive_all`]。
    ///
    /// # 契約
    /// - 拒む: [`Service::receive_all`] の理由
    /// - 後: 受けた長さ @test(processes_behave_like_linux)
    pub(super) fn receive_internet_all(&mut self, fd: i32, pieces: &[Piece], message: Message) -> Result<u64, Failure> {
        let (got, _) = self.receive_all(fd, pieces, message, |service, rest| Ok((service.receive_internet(fd, rest, message)?, Carried::default())))?;
        Ok(got)
    }

    /// `msghdr` の指す並びの長さの合計。
    ///
    /// # 契約
    /// - 拒む: [`Service::header`] の理由
    /// - 後: 長さの合計 @test(uring::rings_receive_everything_like_linux)
    pub(in crate::calls) fn message_length(&mut self, fd: i32, at: Address) -> Result<u64, Failure> {
        Ok(total(&self.header(fd, at)?.pieces))
    }
}
