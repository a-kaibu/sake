//! 機械の中の TCP の接続: 待ち受けの列・つながった端の送り受け・閉じ方。
//!
//! Windows 実機 (guest/winstream.golden・winwait.golden・wincap.golden) で測った規則:
//! - 待ち受けの列に入るのは、待たせる数 (1 より小さければ 1) まで。一杯なら、誰も待っていない port と同じく断られる。
//! - 断られる接続は、約 2 秒で断られる。待たない接続はすぐ WSAEWOULDBLOCK で、断られるまでの二度目の connect は
//!   WSAEALREADY、送り受けは WSAENOTCONN。断られた後の SO_ERROR は何度読んでも WSAECONNREFUSED で、次の connect は
//!   新しい接続を始める。
//! - 切断 (WSAECONNABORTED・WSAECONNRESET) は、一度起きれば後の送り受けの全てに返る。
//! - 閉じた向きの送り受けは WSAESHUTDOWN。
//! - 読まれていない量が 128 KiB より少なければ、送りは丸ごと受け付ける。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use std::collections::VecDeque;

use super::{Denied, Machine};
use crate::inet::outbound::Secure;
use crate::inet::{ANY, Claim, Endpoint, Group, Transport};
use crate::local::{Ends, Trouble};

mod io;

mod parts;
pub use parts::{Filling, Dial, Connected, Failure, outside, How, Accepted};

#[cfg(test)]
mod tests;

/// 読まれていない量がこれより少なければ、送りを受け付ける。
pub const BUFFERED: usize = 128 << 10;

/// 接続が断られるまでの時間 (ナノ秒)。
pub const REFUSAL: u64 = 2_000_000_000;

/// 一度の send と recv で扱う長さの上限。
pub const LARGEST: u32 = 1 << 24;

/// 接続が切れたわけ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Break {
    Aborted,
    Reset,
}

impl Break {
    const fn denied(self) -> Denied {
        match self {
            Break::Aborted => Denied::Aborted,
            Break::Reset => Denied::Reset,
        }
    }
}

/// つながった端。
#[derive(Clone, Copy, Debug, Save)]
pub(super) struct Side {
    pub(super) local: Endpoint,
    remote: Endpoint,
    /// 受ける向きを閉じた。
    deaf: bool,
    /// 送る向きを閉じた。
    mute: bool,
    broken: Option<Break>,
}

impl Side {
    /// 接続が切れたと知った。
    pub(super) const fn broken(&self) -> bool {
        self.broken.is_some()
    }

    pub(super) const fn joined(local: Endpoint, remote: Endpoint) -> Side {
        Side { local, remote, deaf: false, mute: false, broken: None }
    }
}

/// 待ち受けの列。
#[derive(Clone, Debug, Default, Save)]
pub(super) struct Queue {
    /// 並べる数。
    room: u32,
    /// 受け付けを待つ接続の端の番号。
    waiting: VecDeque<u64>,
}

impl Queue {
    pub(super) fn into_waiting(self) -> VecDeque<u64> {
        self.waiting
    }

    /// 受け付けを待つ接続の数。
    pub(super) fn len(&self) -> usize {
        self.waiting.len()
    }

    fn full(&self) -> bool {
        u32::try_from(self.waiting.len()).is_ok_and(|waiting| waiting >= self.room)
    }
}

impl<O: Copy + Ord> Machine<O> {
    /// ソケット `owner` が待ち受けを始める (`listen`)。待ち受けていれば、待たせる数を替える。
    ///
    /// # 契約
    /// - 拒む: UDP なら `OperationNotSupported`、番地を持たなければ `Invalid`、つながっていれば `AlreadyConnected`
    /// - 後: 待ち受ける @test(sake-net-core winsock::tests::the_machine_matches_a_model)
    ///
    /// # Errors
    /// [`Denied`] の理由。
    pub fn listen(&mut self, owner: O, transport: Transport, backlog: i32) -> Result<(), Denied> {
        if transport == Transport::Datagram {
            return Err(Denied::OperationNotSupported);
        }
        let number = *self.numbers.get(&owner).ok_or(Denied::Invalid)?;
        if self.sides.contains_key(&number) {
            return Err(Denied::AlreadyConnected);
        }
        self.ports.listening(number).map_err(super::refused)?;
        let room = backlog.max(1).unsigned_abs();
        self.queues.entry(number).or_default().room = room;
        Ok(())
    }

    /// ソケット `owner` を `dial` の行き先につなぐ (`connect`)。番地の無いソケットには 127.0.0.1 と空いた port を持たせる。
    ///
    /// # 契約
    /// - 拒む: 待ち受けていれば `Invalid`、つながっていれば `AlreadyConnected`、断られる途中なら `AlreadyConnecting`、
    ///   0.0.0.0 か port 0 なら `AddressNotAvailable`
    /// - 後: 127.0.0.0/8 の列に空きのある待ち受けにはつながり、他は [`REFUSAL`] 後に断られる。外は、引き受けていれば呼ぶ側に頼み、他はすぐ [`outside`] の失敗
    ///   @test(sake-net-core winsock::stream::tests::a_connection_is_accepted_and_carries_bytes)
    ///
    /// # Errors
    /// [`Denied`] の理由。
    pub fn connect(&mut self, owner: O, dial: Dial) -> Result<Connected, Denied> {
        self.join(owner, dial, None)
    }

    /// 外の相手 `server` に TLS でつなぐ。呼ぶ側が TLS を話し、ゲストの側は平文を送り受けする。
    ///
    /// # 契約
    /// - 拒む: [`Machine::connect`] の拒むもの。127.0.0.0/8 (機械の中に TLS を話す相手は居ない) なら `OperationNotSupported`
    /// - 後: 引き受けていれば呼ぶ側に頼み、他はすぐ [`outside`] の失敗 @test(sake-net-core winsock::outside::tests::a_secure_dial_is_asked_for_with_its_name)
    ///
    /// # Errors
    /// [`Denied`] の理由。
    pub fn connect_secure(&mut self, owner: O, dial: Dial, server: Secure) -> Result<Connected, Denied> {
        if outside(dial.to.address).is_none() {
            return Err(Denied::OperationNotSupported);
        }
        self.join(owner, dial, Some(server))
    }

    fn join(&mut self, owner: O, dial: Dial, server: Option<Secure>) -> Result<Connected, Denied> {
        let number = self.numbered(owner);
        if self.queues.contains_key(&number) {
            return Err(Denied::Invalid);
        }
        if self.sides.contains_key(&number) {
            return Err(Denied::AlreadyConnected);
        }
        if self.outside.dials.contains_key(&number) || self.refusals.get(&number).is_some_and(|&at| dial.now < at) {
            return Err(Denied::AlreadyConnecting);
        }
        self.refusals.remove(&number);
        self.reasons.remove(&number);
        self.outside.distrust.remove(&number);
        let Dial { to, now } = dial;
        if to.address == ANY || to.port == 0 {
            return Err(Denied::AddressNotAvailable);
        }
        self.records.entry(number).or_default().dial();
        let mut local = self.ports.endpoint(number);
        if local.port == 0 {
            let claim = Claim { transport: Transport::Stream, wanted: Endpoint { address: ANY, port: 0 }, reuse: false, group: Group::Alone };
            self.ports.bind(number, claim, crate::inet::Right::Privileged).map_err(super::refused)?;
            local = self.ports.endpoint(number);
        }
        match outside(to.address) {
            Some(Failure::Unreachable) if self.outside.source.is_some() => {
                self.outside.dials.insert(number, super::outside::Dialing::new(to, server));
                return Ok(Connected::Dialing);
            }
            Some(failure) => return Ok(Connected::FailedAt { at: now, failure }),
            None => {}
        }
        let Some(listener) = self.ports.listener(Transport::Stream, to).filter(|listener| self.queues.get(listener).is_some_and(|queue| !queue.full())) else {
            return Ok(Connected::FailedAt { at: now.saturating_add(REFUSAL), failure: Failure::Refused });
        };
        if local.address == ANY {
            local.address = LOOPBACK;
        }
        let end = self.fresh();
        self.streams.join(Ends { first: number, second: end });
        self.sides.insert(number, Side::joined(local, to));
        self.sides.insert(end, Side::joined(to, local));
        self.ports.adopt(end, Claim { transport: Transport::Stream, wanted: to, reuse: false, group: Group::Alone });
        if let Some(queue) = self.queues.get_mut(&listener) {
            queue.waiting.push_back(end);
        }
        Ok(Connected::Joined)
    }

    /// 待たない接続が、時刻 `at` に理由 `failure` で失敗すると覚える。
    pub fn fail_later(&mut self, owner: O, at: u64, failure: Failure) {
        let number = self.numbered(owner);
        self.refusals.insert(number, at);
        self.reasons.insert(number, failure);
    }

    /// 時刻 `now` までに失敗した待たない接続の理由 (`SO_ERROR`)。
    #[must_use]
    pub fn failure_by_now(&self, owner: O, now: u64) -> Option<Failure> {
        let number = self.numbers.get(&owner)?;
        let &at = self.refusals.get(number)?;
        (now >= at).then(|| self.reasons.get(number).copied().absent(Absent::NotFound, Failure::Refused))
    }

    /// 受け付けを待つ接続があるか。断る理由は [`Machine::accept`] と同じ。
    ///
    /// # Errors
    /// [`Denied`] の理由。
    pub fn pending(&self, owner: O, transport: Transport) -> Result<bool, Denied> {
        if transport == Transport::Datagram {
            return Err(Denied::OperationNotSupported);
        }
        let queue = self.numbers.get(&owner).and_then(|number| self.queues.get(number)).ok_or(Denied::Invalid)?;
        Ok(!queue.waiting.is_empty())
    }

    /// つながった接続が切れているか、切れる失敗がまだ知らされていないか。
    #[must_use]
    pub fn failed(&self, owner: O) -> bool {
        self.numbers.get(&owner).is_some_and(|&number| self.sides.get(&number).is_some_and(|side| side.broken.is_some()) || self.streams.broken(number))
    }

    /// 待ち受けの列の初めの接続を取り出す (`accept`)。[`Machine::adopt`] で持ち主を決める。
    ///
    /// # 契約
    /// - 拒む: UDP なら `OperationNotSupported`、待ち受けていなければ `Invalid`、列が空なら `WouldBlock`
    /// - 後: 列の順 @test(sake-net-core winsock::stream::tests::a_connection_is_accepted_and_carries_bytes)
    ///
    /// # Errors
    /// [`Denied`] の理由。
    pub fn accept(&mut self, owner: O, transport: Transport) -> Result<Accepted, Denied> {
        if transport == Transport::Datagram {
            return Err(Denied::OperationNotSupported);
        }
        let queue = self.numbers.get(&owner).and_then(|number| self.queues.get_mut(number)).ok_or(Denied::Invalid)?;
        let end = queue.waiting.pop_front().ok_or(Denied::WouldBlock)?;
        let remote = self.sides.get(&end).map(|side| side.remote).ok_or(Denied::Invalid)?;
        Ok(Accepted { end, remote })
    }

    /// 受け付けた接続 `accepted` を、ソケット `owner` の物にする。
    pub fn adopt(&mut self, owner: O, accepted: Accepted) {
        self.numbers.insert(owner, accepted.end);
    }

    /// つながった端の番号と、切れていればそのわけ。
    fn joined(&mut self, owner: O) -> Result<u64, Denied> {
        let number = *self.numbers.get(&owner).ok_or(Denied::NotConnected)?;
        let side = self.sides.get_mut(&number).ok_or(Denied::NotConnected)?;
        if side.broken.is_none() {
            side.broken = match self.streams.fault(number) {
                Some(Trouble::ConnectionReset) => Some(Break::Reset),
                Some(_) => Some(Break::Aborted),
                None => None,
            };
        }
        match side.broken {
            Some(broken) => Err(broken.denied()),
            None => Ok(number),
        }
    }
}

/// 127.0.0.1。
const LOOPBACK: [u8; 4] = [127, 0, 0, 1];

/// 流れの断りの Windows の理由。
const fn trouble(trouble: Trouble) -> Denied {
    match trouble {
        Trouble::WouldBlock => Denied::WouldBlock,
        Trouble::ConnectionReset => Denied::Reset,
        Trouble::NoReader => Denied::Aborted,
        Trouble::ConnectionRefused | Trouble::NotConnected => Denied::NotConnected,
        Trouble::NotPermitted | Trouble::MessageTooLong | Trouble::Unmeasured | Trouble::Broken(_) => Denied::Invalid,
    }
}
