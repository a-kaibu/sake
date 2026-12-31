//! 機械の外との通信。ゲストの接続と伝文を [`Outbound`] に並べ、呼ぶ側 (自分の通信の手段を持つ) が運ぶ。
//!
//! 引き受けていなければ ([`Machine::open_network`] を呼ばなければ)、127.0.0.0/8 の外はネットワークに届かないで
//! 失敗する。引き受けた後は、TCP の接続と UDP の伝文が外へ出る。ここは通信をせず、時刻も待ちも知らない。

use sake_ordered::BTreeMap;
use sake_save::Save;

use crate::inet::Endpoint;
use crate::inet::attempts::Unreached;
use crate::inet::outbound::{Distrust, Letter, Outbound, Secure, SecureOutbound, Stalled};
use crate::local::{Ends, Shut, Trouble};

use super::Machine;
use super::resolve::Found;
use super::stream::{Failure, Side};

/// 返事を待っている接続。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Dialing {
    /// つなぐ番地。
    to: Endpoint,
    /// 呼ぶ側に頼んだか。
    asked: bool,
    /// TLS で包むなら、相手に求めること。
    server: Option<Secure>,
}

impl Dialing {
    pub(super) const fn new(to: Endpoint, server: Option<Secure>) -> Dialing {
        Dialing { to, asked: false, server }
    }
}

/// 外へ送る伝文。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Posted {
    /// 送ったソケットの番号。
    pub(super) sender: u64,
    /// 宛先。
    pub(super) to: Endpoint,
    /// 送り手がその宛先に `connect` している。
    pub(super) connected: bool,
    /// 中身。
    pub(super) data: Vec<u8>,
}

/// 名前を引く相手を待つ問い。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub(super) struct Looking {
    /// 引く名前。
    name: Vec<u8>,
    /// 呼ぶ側に頼んだか。
    asked: bool,
    /// 引いた IPv4 の番地 (まだなら `None`)。
    four: Option<Vec<[u8; 4]>>,
    /// 引いた名前に AAAA がある。
    six: bool,
    /// 引いた正しい名前。
    canonical: Option<Vec<u8>>,
}

/// よその機械の名前を引く、呼ぶ側の口。
pub trait Resolver {
    /// まだ受け取っていない、引いてほしい問いと名前。
    fn lookups(&mut self) -> Vec<(u64, Vec<u8>)>;
    /// 問い `lookup` を引いた。問いを止めていれば捨てる。
    fn resolved(&mut self, lookup: u64, found: Found);
}

impl<O: Copy + Ord> Resolver for Machine<O> {
    fn lookups(&mut self) -> Vec<(u64, Vec<u8>)> {
        let mut asked = Vec::new();
        for (&number, looking) in &mut self.outside.lookups {
            if !looking.asked {
                looking.asked = true;
                asked.push((number, looking.name.clone()));
            }
        }
        asked
    }

    fn resolved(&mut self, lookup: u64, Found { four, six, canonical }: Found) {
        if let Some(looking) = self.outside.lookups.get_mut(&lookup) {
            *looking = Looking { four: Some(four), six, canonical, ..std::mem::take(looking) };
        }
    }
}

/// 外との通信の表。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub(super) struct Outside {
    /// 引き受けていれば、この機械が外へ出るときの番地。
    pub(super) source: Option<[u8; 4]>,
    /// 返事を待っている接続。鍵はつなぐ側のソケットの番号。
    pub(super) dials: BTreeMap<u64, Dialing>,
    /// 呼ぶ側が持つ端の番号と、相手のソケットの番号。
    pub(super) ends: BTreeMap<u64, u64>,
    /// まだ呼ぶ側が受け取っていない伝文。
    pub(super) letters: Vec<Posted>,
    /// 名前を引く問い。
    pub(super) lookups: BTreeMap<u64, Looking>,
    /// TLS の相手を信じられなかった接続の訳。鍵はつなぐ側のソケットの番号。
    pub(super) distrust: BTreeMap<u64, Distrust>,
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
    pub const fn open_network(&mut self, source: [u8; 4]) {
        self.outside.source = Some(source);
    }

    /// 外への通信を引き受けているか。
    #[must_use]
    pub const fn networked(&self) -> bool {
        self.outside.source.is_some()
    }

    /// 名前 `name` を引く問いを並べ、その番号を返す。
    ///
    /// # 契約
    /// - 後: 呼ぶ側が [`Resolver::resolved`] で答えるまで [`Machine::answer_of`] は `None` @test(sake-net-core winsock::outside::tests::a_lookup_waits_for_its_answer)
    pub fn look_up(&mut self, name: Vec<u8>) -> u64 {
        let number = self.fresh();
        self.outside.lookups.insert(number, Looking { name, ..Looking::default() });
        number
    }

    /// 問い `lookup` の答えが来ていれば、問いを消して返す。
    pub fn answer_of(&mut self, lookup: u64) -> Option<Found> {
        let looking = self.outside.lookups.get_mut(&lookup)?;
        let four = looking.four.take()?;
        let found = Found { four, six: looking.six, canonical: looking.canonical.take() };
        self.forget_lookup(lookup);
        Some(found)
    }

    /// 問い `lookup` を止める。
    pub fn forget_lookup(&mut self, lookup: u64) {
        self.outside.lookups.remove(&lookup);
    }

    /// ソケット `owner` の TLS の接続が、相手を信じられずに失敗した訳。
    ///
    /// # 契約
    /// - 後: 失敗していなければ `None` @test(sake-net-core winsock::outside::tests::a_secure_dial_is_asked_for_with_its_name)
    #[must_use]
    pub fn distrust_of(&self, owner: O) -> Option<Distrust> {
        self.numbers.get(&owner).and_then(|number| self.outside.distrust.get(number)).copied()
    }

    /// ソケット `owner` の接続が、呼ぶ側の返事を待っているか。
    ///
    /// # 契約
    /// - 後: 返事が来れば偽 @test(sake-net-core winsock::outside::tests::a_dial_is_answered_and_carries_bytes)
    #[must_use]
    pub fn dialing(&self, owner: O) -> bool {
        self.numbers.get(&owner).is_some_and(|number| self.outside.dials.contains_key(number))
    }
}

impl<O: Copy + Ord> SecureOutbound for Machine<O> {
    fn secure_dials(&mut self) -> Vec<(u64, Endpoint, Secure)> {
        let mut asked = Vec::new();
        for (&number, dialing) in &mut self.outside.dials {
            if let Some(server) = &dialing.server
                && !dialing.asked
            {
                asked.push((number, dialing.to, server.clone()));
                dialing.asked = true;
            }
        }
        asked
    }

    fn distrusted(&mut self, dialer: u64, why: Distrust) {
        if self.outside.dials.contains_key(&dialer) {
            self.outside.distrust.insert(dialer, why);
            self.unreached(dialer, Unreached::Refused);
        }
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
            || self.outside.lookups.values().any(|looking| looking.four.is_none())
            || self.mailboxes.values().any(super::datagram::Mailbox::awaits_outside)
    }

    fn dials(&mut self) -> Vec<(u64, Endpoint)> {
        let mut asked = Vec::new();
        for (&number, dialing) in &mut self.outside.dials {
            if !dialing.asked && dialing.server.is_none() {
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
