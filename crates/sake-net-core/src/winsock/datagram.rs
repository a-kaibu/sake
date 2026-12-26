//! UDP のソケット (ws2_32 の `sendto`・`recvfrom` と、UDP の `connect`・`send`・`recv`・`shutdown`)。
//!
//! 話すのは自分の機械の中だけで、送った伝文はすぐ相手の受け口に積まれる。Windows 実機 (guest/winudp.golden・
//! winudprules.golden) で測った規則:
//! - 番地を持たないソケットは、送るか `connect` したときに 0.0.0.0 の空いた port を持つ。`connect` した間、0.0.0.0 に持った
//!   番地は 127.0.0.1 になる。
//! - 伝文は、宛先の番地そのままで持つソケットに届き、いなければ 0.0.0.0 で持つソケットに届く。送り手の番地は持った番地で、
//!   0.0.0.0 なら 127.0.0.1。
//! - 宛先に誰もいなければ、送り手の受け口に「届かなかった」が伝文と同じ列に並び、読むと WSAECONNRESET になる。
//!   相手を決めた受け口が相手でない所から受けた伝文は、知らせずに捨てる。
//! - 外への通信を引き受けていれば ([`super::outside`])、機械の外への伝文は呼ぶ側が運ぶ。
//! - 受け口は、読んでいない中身が [`ROOM`] より少ない間は伝文を積む。空の伝文は [`EMPTIES`] 個まで。
//! - 「届かなかった」は [`FAILURES`] 個までたまる。実機の上限は ICMP の送る速さで決まり、測るたびに 100 から 200 だった。

use std::collections::VecDeque;

use sake_save::Save;

use crate::inet::{ANY, Claim, Endpoint, Right, Transport};
use crate::local::Shut;

use super::stream::How;
use super::{Denied, Machine, refused};

/// 読んでいない中身の長さがこれより少なければ、伝文を積む (`SO_RCVBUF`)。
pub const ROOM: usize = 131_072;
/// たまる空の伝文の数。
pub const EMPTIES: usize = 1261;
/// たまる「届かなかった」の数。
pub const FAILURES: usize = 200;
/// 一つの伝文に入る長さ。
pub const LARGEST: usize = crate::inet::datagrams::LARGEST;
/// 自分の機械。
const LOOPBACK: [u8; 4] = [127, 0, 0, 1];

/// 受け口に並ぶもの。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
enum Entry {
    /// 届いた伝文。
    #[save(1)]
    Data {
        /// 送り手。
        #[save(1)]
        from: Endpoint,
        /// 中身。
        #[save(2)]
        bytes: Vec<u8>,
    },
    /// 送った伝文が届かなかった。
    #[save(2)]
    Failed {
        /// 送った宛先。
        #[save(1)]
        to: Endpoint,
    },
}

/// UDP のソケット一つの受け口。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub(super) struct Mailbox {
    /// `connect` で決めた相手。
    #[save(1)]
    peer: Option<Endpoint>,
    #[save(2)]
    queue: VecDeque<Entry>,
    /// 閉じた向き。
    #[save(3)]
    shut: Shut,
    /// 最後の `connect` が失敗した (`select` の例外の集合に入る)。
    #[save(4)]
    refused: bool,
    /// 機械の外へ送ったことがある (返事が来うる)。
    #[save(5, absent = false)]
    outside: bool,
}

impl Mailbox {
    /// 読んでいない中身の長さの合計。
    fn held(&self) -> usize {
        self.queue.iter().fold(0, |held, entry| match entry {
            Entry::Data { bytes, .. } => held.saturating_add(bytes.len()),
            Entry::Failed { .. } => held,
        })
    }

    fn count(&self, counted: impl Fn(&Entry) -> bool) -> usize {
        self.queue.iter().filter(|entry| counted(entry)).count()
    }

    /// 伝文を積む。入らなければ捨てる。
    pub(super) fn deliver(&mut self, from: Endpoint, data: &[u8]) {
        let empties = self.count(|entry| matches!(entry, Entry::Data { bytes, .. } if bytes.is_empty()));
        if self.peer.is_none_or(|peer| peer == from) && self.held() < ROOM && empties < EMPTIES {
            self.queue.push_back(Entry::Data { from, bytes: data.to_vec() });
        }
    }

    /// `to` へ送った伝文が届かなかった。
    fn fail(&mut self, to: Endpoint) {
        if self.count(|entry| matches!(entry, Entry::Failed { .. })) < FAILURES {
            self.queue.push_back(Entry::Failed { to });
        }
    }

    /// 外へ送った伝文が届かなかった。知らせは `connect` した相手についてだけ受ける。
    pub(super) fn bounced(&mut self) {
        if let Some(peer) = self.peer {
            self.fail(peer);
        }
    }

    /// 外からの返事が来うるか。
    pub(super) const fn awaits_outside(&self) -> bool {
        self.outside
    }

    /// `FIONREAD` の答え。[`ROOM`] を超える分は数えない。空の伝文か知らせだけがあれば 1。
    fn available(&self) -> usize {
        match self.held() {
            0 => usize::from(!self.queue.is_empty()),
            held => held.min(ROOM),
        }
    }
}

/// 受け口の先頭。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Front<'a> {
    /// 届いた伝文。
    Data {
        /// 送り手。
        from: Endpoint,
        /// 中身。
        bytes: &'a [u8],
    },
    /// `to` へ送った伝文が届かなかった。
    Failed {
        /// 送った宛先。
        to: Endpoint,
    },
}

/// 宛先 `to` が自分の機械の中でなければ、断る理由。
const fn unreachable(to: [u8; 4]) -> Option<Denied> {
    match to {
        [127, ..] => None,
        [0, 0, 0, 0] => Some(Denied::AddressNotAvailable),
        [255, 255, 255, 255] => Some(Denied::Forbidden),
        _ => Some(Denied::NetworkUnreachable),
    }
}

impl<O: Copy + Ord> Machine<O> {
    fn mailbox(&self, owner: O) -> Option<&Mailbox> {
        self.mailboxes.get(self.numbers.get(&owner)?)
    }

    /// 番号 `number` のソケットの受け口。無ければ作る。
    fn opened(&mut self, number: u64) -> &mut Mailbox {
        self.mailboxes.entry(number).or_default()
    }

    /// 番地を持たないソケット `number` に、0.0.0.0 の空いた port を持たせる。
    fn automatically_bound(&mut self, number: u64) -> Result<(), Denied> {
        if self.ports.endpoint(number).port != 0 {
            return Ok(());
        }
        let claim = Claim { transport: Transport::Datagram, wanted: Endpoint { address: ANY, port: 0 }, reuse: false };
        self.ports.bind(number, claim, Right::Privileged).map_err(refused)
    }

    /// 番号 `number` のソケットの番地。相手を決めた間、0.0.0.0 は 127.0.0.1。
    pub(super) fn local(&self, number: u64) -> Endpoint {
        let bound = self.ports.endpoint(number);
        match self.mailboxes.get(&number).and_then(|mailbox| mailbox.peer) {
            Some(peer) if bound.address == ANY => Endpoint { address: self.source_to(peer.address), ..bound },
            Some(_) | None => bound,
        }
    }

    /// 0.0.0.0 に持ったソケットが `to` へ送るときの番地。
    const fn source_to(&self, to: [u8; 4]) -> [u8; 4] {
        match (unreachable(to), self.outside.source) {
            (Some(Denied::NetworkUnreachable), Some(source)) => source,
            _ => LOOPBACK,
        }
    }

    /// `to` を断る理由。外への通信を引き受けていれば、外は断らない。
    const fn denied(&self, to: [u8; 4]) -> Option<Denied> {
        match unreachable(to) {
            Some(Denied::NetworkUnreachable) if self.outside.source.is_some() => None,
            denied => denied,
        }
    }

    /// UDP のソケットの相手を決めるか、0.0.0.0:0 なら外す。
    ///
    /// # 契約
    /// - 拒む: 外していない相手の無いソケットと、0.0.0.0 の番地は `AddressNotAvailable`、255.255.255.255 は `Forbidden`、
    ///   自分の機械の外は `NetworkUnreachable`
    /// - 後: 番地を持たなければ持つ。積んだ伝文は残る @test(sake-net-core winsock::datagram::tests::a_connected_socket_hears_only_its_peer)
    /// - 変える: self
    /// - 失敗: 変えうる self — 番地を持ち、例外の印が付く
    ///
    /// 篩型で絞らない: どの持ち主と宛先でも
    ///
    /// # Errors
    /// [`Denied`] の理由。
    pub fn datagram_connect(&mut self, owner: O, to: Endpoint) -> Result<(), Denied> {
        let number = self.numbered(owner);
        self.automatically_bound(number)?;
        let self_denied = self.denied(to.address);
        let mailbox = self.opened(number);
        let answer = if to == Endpoint::default() && mailbox.peer.is_some() {
            mailbox.peer = None;
            Ok(())
        } else if let Some(denied) = self_denied {
            Err(denied)
        } else {
            mailbox.peer = Some(to);
            Ok(())
        };
        mailbox.refused = answer.is_err();
        answer
    }

    /// `data` を `to` (`None` なら `connect` の相手) へ送る。
    ///
    /// # 契約
    /// - 拒む: 送る向きを閉じていれば `Shutdown`、相手が無ければ `NotConnected`、[`LARGEST`] を超えれば
    ///   `MessageTooLong`、宛先は [`Self::datagram_connect`] と同じ理由
    /// - 後: 届くか、送り手に「届かなかった」が並ぶか、相手の受け口が捨てる
    ///   @test(sake-net-core winsock::datagram::tests::a_datagram_is_delivered_or_reported)
    /// - 変える: self
    /// - 失敗: 変えない self
    ///
    /// 篩型で絞らない: どの持ち主と宛先と中身でも
    ///
    /// # Errors
    /// [`Denied`] の理由。
    pub fn datagram_send(&mut self, owner: O, to: Option<Endpoint>, data: &[u8]) -> Result<usize, Denied> {
        let mailbox = self.mailbox(owner);
        if mailbox.is_some_and(|mailbox| mailbox.shut.write) {
            return Err(Denied::Shutdown);
        }
        let Some(to) = to.or(mailbox.and_then(|mailbox| mailbox.peer)) else { return Err(Denied::NotConnected) };
        if data.len() > LARGEST {
            return Err(Denied::MessageTooLong);
        }
        if let Some(denied) = self.denied(to.address) {
            return Err(denied);
        }
        let number = self.numbered(owner);
        self.automatically_bound(number)?;
        if unreachable(to.address) == Some(Denied::NetworkUnreachable) {
            let connected = self.mailboxes.get(&number).and_then(|mailbox| mailbox.peer) == Some(to);
            self.opened(number).outside = true;
            self.outside.letters.push(super::outside::Posted { sender: number, to, connected, data: data.to_vec() });
            return Ok(data.len());
        }
        let bound = self.ports.endpoint(number);
        let from = if bound.address == ANY { Endpoint { address: LOOPBACK, ..bound } } else { bound };
        let holders = self.ports.datagram_holders(to.port);
        let at = |address: [u8; 4]| holders.iter().rev().find(|&&(_, held)| held == address).map(|&(holder, _)| holder);
        match at(to.address).or_else(|| at(ANY)) {
            Some(holder) => self.opened(holder).deliver(from, data),
            None => self.opened(number).fail(to),
        }
        Ok(data.len())
    }

    /// 受け口の先頭。
    ///
    /// # 契約
    /// - 拒む: 番地が無ければ `Invalid`、受ける向きを閉じていれば `Shutdown`、何も無ければ `WouldBlock`
    /// - 後: 送った順 @test(sake-net-core winsock::datagram::tests::a_datagram_is_delivered_or_reported)
    ///
    /// 篩型で絞らない: どの持ち主でも
    ///
    /// # Errors
    /// [`Denied`] の理由。
    pub fn datagram_front(&self, owner: O) -> Result<Front<'_>, Denied> {
        let number = *self.numbers.get(&owner).ok_or(Denied::Invalid)?;
        if self.ports.endpoint(number).port == 0 {
            return Err(Denied::Invalid);
        }
        let Some(mailbox) = self.mailboxes.get(&number) else { return Err(Denied::WouldBlock) };
        if mailbox.shut.read {
            return Err(Denied::Shutdown);
        }
        match mailbox.queue.front() {
            None => Err(Denied::WouldBlock),
            Some(Entry::Data { from, bytes }) => Ok(Front::Data { from: *from, bytes }),
            Some(&Entry::Failed { to }) => Ok(Front::Failed { to }),
        }
    }

    /// 受け口の先頭を取り除く。
    pub fn datagram_consume(&mut self, owner: O) {
        if let Some(mailbox) = self.numbers.get(&owner).and_then(|number| self.mailboxes.get_mut(number)) {
            mailbox.queue.pop_front();
        }
    }

    /// 向きを閉じる。相手も番地も無くてよい。
    ///
    /// # 契約
    /// - 後: 閉じた向きは開かない @test(sake-net-core winsock::datagram::tests::a_shut_direction_stays_shut)
    /// - 変える: self
    ///
    /// 篩型で絞らない: どの持ち主でも
    pub fn datagram_shutdown(&mut self, owner: O, how: How) {
        let number = self.numbered(owner);
        let mailbox = self.opened(number);
        mailbox.shut = mailbox.shut.and(Shut { read: how != How::Send, write: how != How::Receive });
    }

    /// UDP のソケットの相手。
    #[must_use]
    pub fn datagram_peer(&self, owner: O) -> Option<Endpoint> {
        self.mailbox(owner).and_then(|mailbox| mailbox.peer)
    }

    /// `FIONREAD` の答え。
    #[must_use]
    pub fn datagram_available(&self, owner: O) -> usize {
        match self.mailbox(owner) {
            Some(mailbox) => mailbox.available(),
            None => 0,
        }
    }

    /// 読めるか (何か並んでいる) と、例外があるか (`connect` が失敗した)。
    pub(super) fn datagram_marks(&self, owner: O) -> (bool, bool) {
        match self.mailbox(owner) {
            Some(mailbox) => (!mailbox.queue.is_empty(), mailbox.refused),
            None => (false, false),
        }
    }
}

#[cfg(test)]
mod tests;
