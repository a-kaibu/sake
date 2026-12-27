//! 送る・受ける・止める・状態を見る。

use super::How;
use sake_num::{Absent, OrAbsent as _};
use super::super::select::Interest;
use super::super::{Denied, Machine};
use crate::inet::{Endpoint, Transport};
use crate::local::Shut;
use super::{BUFFERED, trouble};

impl<O: Copy + Ord> Machine<O> {
    /// つながった相手へ送り、受け付けた長さを返す (`send`)。
    ///
    /// # 契約
    /// - 拒む: つながっていなければ `NotConnected`、切れていれば `Aborted` か `Reset`、送る向きを閉じていれば `Shutdown`、
    ///   相手の読み残しが [`BUFFERED`] 以上なら `WouldBlock`
    /// - 後: 相手が読める @test(sake-net-core winsock::stream::tests::a_connection_is_accepted_and_carries_bytes)
    ///
    /// # Errors
    /// [`Denied`] の理由。
    pub fn send(&mut self, owner: O, data: &[u8]) -> Result<usize, Denied> {
        let number = self.joined(owner)?;
        if self.sides.get(&number).is_some_and(|side| side.mute) {
            return Err(Denied::Shutdown);
        }
        if !data.is_empty() && self.streams.peer(number).is_some_and(|peer| self.streams.waiting(peer) >= BUFFERED) {
            return Err(Denied::WouldBlock);
        }
        self.streams.send(number, data).map_err(trouble)
    }

    /// 届いた内容を `out` に写し、長さを返す (`recv`)。`keep` なら読んだことにしない (MSG_PEEK)。
    ///
    /// # 契約
    /// - 拒む: つながっていなければ `NotConnected`、切れていれば `Aborted` か `Reset`、受ける向きを閉じていれば `Shutdown`、
    ///   何も無くて相手が開いていれば `WouldBlock` (長さ 0 の `out` でも)
    /// - 後: 送った順。相手が終えて読み切れば 0 @test(sake-net-core winsock::stream::tests::a_connection_is_accepted_and_carries_bytes)
    ///
    /// # Errors
    /// [`Denied`] の理由。
    pub fn receive(&mut self, owner: O, out: &mut [u8], keep: bool) -> Result<usize, Denied> {
        let number = self.joined(owner)?;
        if self.sides.get(&number).is_some_and(|side| side.deaf) {
            return Err(Denied::Shutdown);
        }
        if out.is_empty() && self.streams.waiting(number) == 0 && !self.streams.over(number) {
            return Err(Denied::WouldBlock);
        }
        let got = if keep { self.streams.peek(number, out) } else { self.streams.take(number, out) };
        got.map_err(trouble)
    }

    /// 向きを閉じる (`shutdown`)。
    ///
    /// # 契約
    /// - 拒む: つながっていなければ `NotConnected`
    /// - 後: 送る向きを閉じると、相手は読み切って終わりを読む @test(sake-net-core winsock::stream::tests::a_connection_is_accepted_and_carries_bytes)
    ///
    /// # Errors
    /// [`Denied`] の理由。
    pub fn shutdown(&mut self, owner: O, how: How) -> Result<(), Denied> {
        let number = *self.numbers.get(&owner).ok_or(Denied::NotConnected)?;
        let side = self.sides.get_mut(&number).ok_or(Denied::NotConnected)?;
        side.deaf |= how != How::Send;
        side.mute |= how != How::Receive;
        if how != How::Receive {
            self.streams.shutdown(number, Shut { read: false, write: true }).map_err(trouble)?;
        }
        Ok(())
    }

    /// ソケット `owner` が時刻 `now` に読める・書ける・例外があるか (`select`)。
    ///
    /// # 契約
    /// - 後: 待ち受けは接続を待たせていれば読める。つながった端は、読むものがあるか終わりか切れていれば読め、相手の読み残しが
    ///   [`BUFFERED`] より少ないか切れていれば書ける。UDP は書けて、並ぶものがあれば読め、`connect` が失敗していれば例外。断られた待たない接続は例外
    ///   @test(sake-net-core winsock::select::tests::the_machine_tells_what_is_ready)
    #[must_use]
    pub fn readiness(&self, owner: O, transport: Transport, now: u64) -> Interest {
        if transport == Transport::Datagram {
            let (read, except) = self.datagram_marks(owner);
            return Interest { read, write: true, except };
        }
        let Some(&number) = self.numbers.get(&owner) else { return Interest::default() };
        if let Some(queue) = self.queues.get(&number) {
            return Interest { read: !queue.waiting.is_empty(), write: false, except: false };
        }
        if self.sides.contains_key(&number) {
            let cut = self.failed(owner);
            let full = self.streams.peer(number).is_some_and(|peer| self.streams.waiting(peer) >= BUFFERED);
            let read = cut || self.streams.waiting(number) != 0 || self.streams.over(number);
            return Interest { read, write: cut || !full, except: false };
        }
        Interest { read: false, write: false, except: self.failure_by_now(owner, now).is_some() }
    }

    /// 待たない接続がまだ断られていなければ、断られる時刻 (ナノ秒)。
    #[must_use]
    pub fn refusal_after(&self, owner: O, now: u64) -> Option<u64> {
        let at = *self.refusals.get(self.numbers.get(&owner)?)?;
        (now < at).then_some(at)
    }

    /// 読んでいない長さ (`FIONREAD`)。
    #[must_use]
    pub fn available(&self, owner: O) -> usize {
        self.numbers.get(&owner).map(|&number| self.streams.waiting(number)).absent(Absent::NotFound, 0)
    }

    /// 相手の番地 (`getpeername`)。
    #[must_use]
    pub fn remote(&self, owner: O) -> Option<Endpoint> {
        self.numbers.get(&owner).and_then(|number| self.sides.get(number)).map(|side| side.remote).or_else(|| self.datagram_peer(owner))
    }
}
