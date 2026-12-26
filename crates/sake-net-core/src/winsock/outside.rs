//! 機械の外との通信。ゲストの接続と伝文を [`Outbound`] に並べ、呼ぶ側 (自分の通信の手段を持つ) が運ぶ。
//!
//! 引き受けていなければ ([`Machine::open_network`] を呼ばなければ)、127.0.0.0/8 の外はネットワークに届かないで
//! 失敗する。引き受けた後は、TCP の接続と UDP の伝文が外へ出る。ここは通信をせず、時刻も待ちも知らない。

use sake_ordered::BTreeMap;
use sake_save::Save;

use crate::inet::Endpoint;
use crate::inet::attempts::Unreached;
use crate::inet::outbound::{Letter, Outbound, Stalled};
use crate::local::{Ends, Shut, Trouble};

use super::Machine;
use super::stream::{Failure, Side};

/// 返事を待っている接続。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Dialing {
    /// つなぐ番地。
    #[save(1)]
    to: Endpoint,
    /// 呼ぶ側に頼んだか。
    #[save(2)]
    asked: bool,
}

impl Dialing {
    pub(super) const fn new(to: Endpoint) -> Dialing {
        Dialing { to, asked: false }
    }
}

/// 外へ送る伝文。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Posted {
    /// 送ったソケットの番号。
    #[save(1)]
    pub(super) sender: u64,
    /// 宛先。
    #[save(2)]
    pub(super) to: Endpoint,
    /// 送り手がその宛先に `connect` している。
    #[save(3)]
    pub(super) connected: bool,
    /// 中身。
    #[save(4)]
    pub(super) data: Vec<u8>,
}

/// 外との通信の表。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub(super) struct Outside {
    /// 引き受けていれば、この機械が外へ出るときの番地。
    #[save(1)]
    pub(super) source: Option<[u8; 4]>,
    /// 返事を待っている接続。鍵はつなぐ側のソケットの番号。
    #[save(2)]
    pub(super) dials: BTreeMap<u64, Dialing>,
    /// 呼ぶ側が持つ端の番号と、相手のソケットの番号。
    #[save(3)]
    pub(super) ends: BTreeMap<u64, u64>,
    /// まだ呼ぶ側が受け取っていない伝文。
    #[save(4)]
    pub(super) letters: Vec<Posted>,
}

/// 流れの失敗を、呼ぶ側の言葉にする。
const fn stalled(trouble: Trouble) -> Stalled {
    match trouble {
        Trouble::WouldBlock => Stalled::Later,
        Trouble::ConnectionReset | Trouble::NoReader => Stalled::Gone,
        Trouble::Broken(what) => Stalled::Broken(what),
        Trouble::ConnectionRefused | Trouble::NotConnected | Trouble::NotPermitted | Trouble::MessageTooLong | Trouble::Unmeasured => Stalled::Broken("外の接続の流れが食い違っている"),
    }
}

/// 届かなかったわけの、ゲストに返す理由。
const fn failure(why: Unreached) -> Failure {
    match why {
        Unreached::Refused => Failure::Refused,
        Unreached::Network | Unreached::Host => Failure::Unreachable,
        Unreached::TimedOut => Failure::TimedOut,
    }
}

impl<O: Copy + Ord> Machine<O> {
    /// 外への通信を引き受ける。`source` はこの機械が外へ出るときの番地。
    ///
    /// # 契約
    /// - 後: この後の 127.0.0.0/8 の外への接続と伝文は [`Outbound`] に並ぶ @test(sake-net-core winsock::outside::tests::a_dial_is_answered_and_carries_bytes)
    /// - 変える: self
    ///
    /// 篩型で絞らない: どの番地でも
    pub const fn open_network(&mut self, source: [u8; 4]) {
        self.outside.source = Some(source);
    }

    /// ソケット `owner` の接続が、呼ぶ側の返事を待っているか。
    ///
    /// # 契約
    /// - 後: 返事が来れば偽 @test(sake-net-core winsock::outside::tests::a_dial_is_answered_and_carries_bytes)
    ///
    /// 篩型で絞らない: どの持ち主でも
    #[must_use]
    pub fn dialing(&self, owner: O) -> bool {
        self.numbers.get(&owner).is_some_and(|number| self.outside.dials.contains_key(number))
    }
}

impl<O: Copy + Ord> Outbound for Machine<O> {
    type Dialer = u64;
    type Sender = u64;
    type Socket = u64;

    fn networking(&self) -> bool {
        !self.outside.dials.is_empty()
            || !self.outside.ends.is_empty()
            || !self.outside.letters.is_empty()
            || self.mailboxes.values().any(super::datagram::Mailbox::awaits_outside)
    }

    fn dials(&mut self) -> Vec<(u64, Endpoint)> {
        let mut asked = Vec::new();
        for (&number, dialing) in &mut self.outside.dials {
            if !dialing.asked {
                dialing.asked = true;
                asked.push((number, dialing.to));
            }
        }
        asked
    }

    fn dialled(&mut self, dialer: u64, local: Endpoint) -> Result<Option<u64>, Stalled> {
        let Some(Dialing { to, .. }) = self.outside.dials.remove(&dialer) else { return Ok(None) };
        let end = self.fresh();
        self.streams.join(Ends { first: dialer, second: end });
        self.sides.insert(dialer, Side::joined(local, to));
        self.outside.ends.insert(end, dialer);
        Ok(Some(end))
    }

    fn unreached(&mut self, dialer: u64, why: Unreached) {
        if self.outside.dials.remove(&dialer).is_some() {
            // (時刻 0 はもう過ぎている)
            self.refusals.insert(dialer, 0);
            self.reasons.insert(dialer, failure(why));
        }
    }

    fn receive(&mut self, socket: &u64, out: &mut [u8]) -> Result<usize, Stalled> {
        self.streams.take(*socket, out).map_err(stalled)
    }

    fn send(&mut self, socket: &u64, data: &[u8]) -> Result<usize, Stalled> {
        self.streams.send(*socket, data).map_err(stalled)
    }

    fn finish(&mut self, socket: &u64) -> Result<(), Stalled> {
        self.streams.shutdown(*socket, Shut { read: false, write: true }).map_err(stalled)
    }

    fn close(&mut self, socket: u64) {
        self.outside.ends.remove(&socket);
        self.streams.close(socket);
    }

    fn reset(&mut self, socket: u64) {
        self.outside.ends.remove(&socket);
        self.streams.abort(socket);
    }

    fn letters(&mut self) -> Vec<Letter<u64>> {
        std::mem::take(&mut self.outside.letters).into_iter().map(|posted| Letter { sender: posted.sender, to: posted.to, connected: posted.connected, data: posted.data }).collect()
    }

    fn deliver(&mut self, sender: u64, from: Endpoint, data: &[u8]) {
        if let Some(mailbox) = self.mailboxes.get_mut(&sender) {
            mailbox.deliver(from, data);
        }
    }

    fn bounce(&mut self, sender: u64, _why: Unreached) {
        if let Some(mailbox) = self.mailboxes.get_mut(&sender) {
            mailbox.bounced();
        }
    }

    fn listening(&self, sender: u64) -> bool {
        self.mailboxes.contains_key(&sender)
    }
}

#[cfg(test)]
mod tests;
