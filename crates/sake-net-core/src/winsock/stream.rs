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

use super::select::Interest;
use super::{Denied, Machine};
use crate::inet::{ANY, Claim, Endpoint, Transport};
use crate::local::{Ends, Shut, Trouble};

#[cfg(test)]
mod tests;

/// 読まれていない量がこれより少なければ、送りを受け付ける。
pub const BUFFERED: usize = 128 << 10;

/// 接続が断られるまでの時間 (ナノ秒)。
pub const REFUSAL: u64 = 2_000_000_000;

/// 一度の send と recv で扱う長さの上限。
pub const LARGEST: u32 = 1 << 24;

/// 受けている途中の recv の入れ物: 長さと、書いた長さと、長さの分を揃えるまで待つか (MSG_WAITALL)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Filling {
    #[save(1)]
    len: u32,
    #[save(2)]
    got: u32,
    #[save(3)]
    all: bool,
}

impl Filling {
    /// 長さ `len` の空の入れ物。
    #[must_use]
    pub const fn new(len: u32, all: bool) -> Filling {
        Filling { len, got: 0, all }
    }

    /// 書いた長さ。
    #[must_use]
    pub const fn got(self) -> u32 {
        self.got
    }

    /// 次に受け取る長さ ([`LARGEST`] まで)。
    #[must_use]
    pub const fn room(self) -> u32 {
        let left = self.len.saturating_sub(self.got);
        if left < LARGEST { left } else { LARGEST }
    }

    /// 入れ物の番地 `base` のうち、次に書く番地。
    #[must_use]
    pub const fn at(self, base: u32) -> u32 {
        base.wrapping_add(self.got)
    }

    /// `count` 書いた後の入れ物。
    #[must_use]
    pub const fn took(self, count: u32) -> Filling {
        Filling { got: self.got.saturating_add(count), ..self }
    }

    /// `count` 受けた後も待つか: 揃えるまで待つ入れ物で、何か届いたがまだ足りない。
    #[must_use]
    pub const fn wants_more(self, count: u32) -> bool {
        self.all && count != 0 && self.got < self.len
    }
}

/// 接続が切れたわけ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Break {
    #[save(1)]
    Aborted,
    #[save(2)]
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
    #[save(1)]
    pub(super) local: Endpoint,
    #[save(2)]
    remote: Endpoint,
    /// 受ける向きを閉じた。
    #[save(3)]
    deaf: bool,
    /// 送る向きを閉じた。
    #[save(4)]
    mute: bool,
    #[save(5)]
    broken: Option<Break>,
}

impl Side {
    pub(super) const fn joined(local: Endpoint, remote: Endpoint) -> Side {
        Side { local, remote, deaf: false, mute: false, broken: None }
    }
}

/// 待ち受けの列。
#[derive(Clone, Debug, Default, Save)]
pub(super) struct Queue {
    /// 並べる数。
    #[save(1)]
    room: u32,
    /// 受け付けを待つ接続の端の番号。
    #[save(2)]
    waiting: VecDeque<u64>,
}

impl Queue {
    pub(super) fn into_waiting(self) -> VecDeque<u64> {
        self.waiting
    }

    fn full(&self) -> bool {
        u32::try_from(self.waiting.len()).is_ok_and(|waiting| waiting >= self.room)
    }
}

/// `connect` の行き先と時刻。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dial {
    /// つなぐ番地と port。
    pub to: Endpoint,
    /// 今の時刻 (ナノ秒)。
    pub now: u64,
}

/// `connect` の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Connected {
    /// つながった。
    Joined,
    /// 外へ頼んだ。成り行きは後で分かる ([`Machine::dialing`])。
    Dialing,
    /// この時刻に、この理由で失敗する。
    FailedAt {
        /// 失敗する時刻 (ナノ秒)。
        at: u64,
        /// 理由。
        failure: Failure,
    },
}

/// つながらなかった理由。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Failure {
    /// 相手が待ち受けていない (WSAECONNREFUSED)。
    #[default]
    #[save(1)]
    Refused,
    /// 行き先への道が無い (WSAENETUNREACH)。
    #[save(2)]
    Unreachable,
    /// 行き先にできない番地 (WSAEADDRNOTAVAIL)。
    #[save(3)]
    NoAddress,
    /// 返事が無い (WSAETIMEDOUT)。
    #[save(4)]
    TimedOut,
}

/// 外への網の無い機械が番地 `address` へつないだときの失敗。127.0.0.0/8 は機械の中で、`None`。
///
/// # 契約
/// - 後: 多重の宛先と 255.255.255.255 は `NoAddress`、ほかの機械の外は `Unreachable` @test(sake-net-core winsock::stream::tests::outside_addresses_never_join)
///
/// 篩型で絞らない: どの番地でも
#[must_use]
pub const fn outside(address: [u8; 4]) -> Option<Failure> {
    match address {
        [127, ..] => None,
        [224..=239, ..] | [255, 255, 255, 255] => Some(Failure::NoAddress),
        _ => Some(Failure::Unreachable),
    }
}

/// `shutdown` の閉じる向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// SD_RECEIVE。
    Receive,
    /// SD_SEND。
    Send,
    /// SD_BOTH。
    Both,
}

impl How {
    /// `shutdown` の引数の向き。
    #[must_use]
    pub const fn of(how: u32) -> Option<How> {
        match how {
            0 => Some(How::Receive),
            1 => Some(How::Send),
            2 => Some(How::Both),
            _ => None,
        }
    }
}

/// 受け付けた接続。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Accepted {
    end: u64,
    /// 相手の番地。
    pub remote: Endpoint,
}

impl<O: Copy + Ord> Machine<O> {
    /// ソケット `owner` が待ち受けを始める (`listen`)。待ち受けていれば、待たせる数を替える。
    ///
    /// # 契約
    /// - 拒む: UDP なら `OperationNotSupported`、番地を持たなければ `Invalid`、つながっていれば `AlreadyConnected`
    /// - 後: 待ち受ける @test(sake-net-core winsock::tests::the_machine_matches_a_model)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 待たせる数はどの値でも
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: どの行き先でも
    ///
    /// # Errors
    /// [`Denied`] の理由。
    pub fn connect(&mut self, owner: O, dial: Dial) -> Result<Connected, Denied> {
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
        let Dial { to, now } = dial;
        if to.address == ANY || to.port == 0 {
            return Err(Denied::AddressNotAvailable);
        }
        let mut local = self.ports.endpoint(number);
        if local.port == 0 {
            let claim = Claim { transport: Transport::Stream, wanted: Endpoint { address: ANY, port: 0 }, reuse: false };
            self.ports.bind(number, claim, crate::inet::Right::Privileged).map_err(super::refused)?;
            local = self.ports.endpoint(number);
        }
        match outside(to.address) {
            Some(Failure::Unreachable) if self.outside.source.is_some() => {
                self.outside.dials.insert(number, super::outside::Dialing::new(to));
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
        self.ports.adopt(end, Claim { transport: Transport::Stream, wanted: to, reuse: false });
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: どの持ち主でも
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

    /// つながった相手へ送り、受け付けた長さを返す (`send`)。
    ///
    /// # 契約
    /// - 拒む: つながっていなければ `NotConnected`、切れていれば `Aborted` か `Reset`、送る向きを閉じていれば `Shutdown`、
    ///   相手の読み残しが [`BUFFERED`] 以上なら `WouldBlock`
    /// - 後: 相手が読める @test(sake-net-core winsock::stream::tests::a_connection_is_accepted_and_carries_bytes)
    /// - 変える: self
    ///
    /// 篩型で絞らない: どの内容でも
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
    /// - 変える: self, out
    ///
    /// 篩型で絞らない: 長さはどの値でも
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: どの持ち主でも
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
    ///
    /// 篩型で絞らない: どの持ち主でも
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
