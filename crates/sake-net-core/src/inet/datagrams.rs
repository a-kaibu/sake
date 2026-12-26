//! UDP の受け口。
//!
//! 同じ機械の中では、送った伝文はすぐ相手の受け口に積まれる。積める量は、伝文一つごとに
//! カーネルが数える大きさ (`truesize`) の合計で、読んだ分は受け口の 4 分の 1 がたまるか空になるまで戻らない。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use std::collections::VecDeque;

use super::attempts::Unreached;
use super::{ANY, Endpoint};
use crate::local::Shut;

/// 一つの伝文に入る長さ (IPv4 の 65535 から IP と UDP の見出しを除く)。
pub const LARGEST: usize = 65_507;

/// 受け口の大きさ (`SO_RCVBUF` の初めの値)。
pub const ROOM: usize = 212_992;

/// 長さ `length` の伝文が受け口で占める大きさ。
///
/// # 契約
/// - 後: 長さと見出し以上で、長いほど小さくならない @test(sake-net-core inet::datagrams::tests::longer_datagrams_cost_more)
///
/// 篩型で絞らない: どの値でも
#[must_use]
pub const fn cost(length: usize) -> usize {
    // (小さい伝文は `kmalloc` の区切り、大きい伝文はページに置く)
    match length.saturating_add(635) {
        0..=832 => 832,
        833..=1280 => 1280,
        1281..=2304 => 2304,
        2305..=4352 => 4352,
        4353..=8448 => 8448,
        _ if length.saturating_add(832) < 16_640 => 16_640,
        _ => length.saturating_add(832),
    }
}

/// 届いた伝文。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Datagram {
    /// 送り手の番地と port。
    pub from: Endpoint,
    /// 中身。
    pub data: Vec<u8>,
}

/// 受け口の一つ。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Inbox {
    /// `connect` で決めた相手。
    peer: Option<Endpoint>,
    queue: VecDeque<Datagram>,
    /// 積んでいる伝文の大きさ。
    held: usize,
    /// 読んだが、まだ戻していない大きさ。
    owed: usize,
    /// 入らずに捨てた数。
    dropped: u32,
    /// 送った伝文が届かなかったという知らせで、まだ伝えていないもの。
    failed: Option<Unreached>,
    /// 機械の外へ送ったことがある (返事が来うる)。
    outside: bool,
    shut: Shut,
    /// port は、頼まれずに選んだ (外すと放す)。
    chosen: bool,
}

/// 機械の外へ送る伝文。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outgoing {
    /// 送ったソケットの番号。
    pub id: u64,
    /// 宛先。
    pub to: Endpoint,
    /// 送り手がその宛先に `connect` している。
    pub connected: bool,
    /// 中身。
    pub data: Vec<u8>,
}

/// UDP の受け口の全てと、まだ運んでいない外への伝文。鍵はソケットの番号。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Datagrams {
    inboxes: BTreeMap<u64, Inbox>,
    outbox: Vec<Outgoing>,
}

impl Datagrams {
    /// 受け口が一つも無い状態。
    #[must_use]
    pub const fn new() -> Datagrams {
        Datagrams { inboxes: BTreeMap::new(), outbox: Vec::new() }
    }

    /// ソケット `id` の受け口を作る。
    pub fn open(&mut self, id: u64) {
        self.inboxes.insert(id, Inbox::default());
    }

    /// ソケット `id` の受け口を捨てる。
    pub fn close(&mut self, id: u64) {
        self.inboxes.remove(&id);
    }

    /// port を頼まれずに選んだことを覚える。
    pub fn choose(&mut self, id: u64) {
        if let Some(inbox) = self.inboxes.get_mut(&id) {
            inbox.chosen = true;
        }
    }

    /// port を頼まれずに選んだか。
    #[must_use]
    pub fn chosen(&self, id: u64) -> bool {
        self.inboxes.get(&id).is_some_and(|inbox| inbox.chosen)
    }

    /// `port` を持つ受け口 (後から持ったものが後ろ) のうち、`from` から `to` への伝文を受けるもの。番地がそのままで
    /// 相手を決めたものほど先で、同じなら後から持ったもの。
    ///
    /// # 契約
    /// - 後: 相手を決めた受け口は、相手からだけ受ける @test(sake-net-core inet::datagrams::tests::a_datagram_finds_the_closest_socket)
    ///
    /// 篩型で絞らない: どの値でも
    #[must_use]
    pub fn receiver(&self, holders: &[(u64, [u8; 4])], to: [u8; 4], from: Endpoint) -> Option<u64> {
        let mut best: Option<(u64, (bool, bool))> = None;
        for &(id, address) in holders {
            let Some(inbox) = self.inboxes.get(&id) else { continue };
            // (相手を決めると、番地を決めていない受け口は 127.0.0.1 になる)
            let local = if address == ANY && inbox.peer.is_some() { [127, 0, 0, 1] } else { address };
            if (local != to && local != ANY) || inbox.peer.is_some_and(|peer| peer != from) {
                continue;
            }
            let score = (local == to, inbox.peer.is_some());
            if best.is_none_or(|(_, held)| score >= held) {
                best = Some((id, score));
            }
        }
        best.map(|(id, _)| id)
    }

    /// 相手を決めるか、外す。積んだ伝文は残る。
    pub fn connect(&mut self, id: u64, peer: Option<Endpoint>) {
        if let Some(inbox) = self.inboxes.get_mut(&id) {
            inbox.peer = peer;
        }
    }

    /// `connect` で決めた相手。
    #[must_use]
    pub fn peer(&self, id: u64) -> Option<Endpoint> {
        self.inboxes.get(&id).and_then(|inbox| inbox.peer)
    }

    /// 伝文を積む。入らなければ捨てる (送り手には知らせない)。
    ///
    /// # 契約
    /// - 後: 占める大きさの合計が [`ROOM`] を超える伝文は積まない @test(sake-net-core inet::datagrams::tests::a_full_queue_drops)
    /// - 変える: self
    ///
    /// 篩型で絞らない: どの値でも
    pub fn deliver(&mut self, id: u64, datagram: Datagram) {
        if let Some(inbox) = self.inboxes.get_mut(&id) {
            let size = cost(datagram.data.len());
            if inbox.held.saturating_add(inbox.owed).saturating_add(size) <= ROOM {
                inbox.held = inbox.held.saturating_add(size);
                inbox.queue.push_back(datagram);
            } else {
                inbox.dropped = inbox.dropped.saturating_add(1);
            }
        }
    }

    /// 受け口の占めている大きさと、捨てた数。
    ///
    /// # 契約
    /// - 後: 積んだ分と戻していない分の合計 @test(sake-net-core inet::datagrams::tests::a_full_queue_drops)
    ///
    /// 篩型で絞らない: 番号はどの値でも
    #[must_use]
    pub fn usage(&self, id: u64) -> (usize, u32) {
        self.inboxes.get(&id).map(|inbox| (inbox.held.saturating_add(inbox.owed), inbox.dropped)).absent(Absent::NotFound, (0, 0))
    }

    /// 送った伝文の先に port が無かった。相手を決めた受け口だけが覚える。
    pub fn refuse(&mut self, id: u64) {
        if let Some(inbox) = self.inboxes.get_mut(&id)
            && inbox.peer.is_some()
        {
            inbox.failed = Some(Unreached::Refused);
        }
    }

    /// まだ伝えていない知らせがあれば、伝えたことにして返す。
    pub fn fault(&mut self, id: u64) -> Option<Unreached> {
        self.inboxes.get_mut(&id).and_then(|inbox| inbox.failed.take())
    }

    /// 外へ送る伝文を並べる。
    pub fn post(&mut self, letter: Outgoing) {
        if let Some(inbox) = self.inboxes.get_mut(&letter.id) {
            inbox.outside = true;
            self.outbox.push(letter);
        }
    }

    /// まだ運んでいない外への伝文を、送った順に取り出す。
    pub fn collect(&mut self) -> Vec<Outgoing> {
        std::mem::take(&mut self.outbox)
    }

    /// 外から届いた伝文を `id` に積む。相手を決めていれば、相手からだけ受ける。
    ///
    /// # 契約
    /// - 後: 相手でない所からの伝文は積まない @test(sake-net-core inet::datagrams::tests::outside_letters_and_answers)
    /// - 変える: self
    ///
    /// 篩型で絞らない: どの値でも
    pub fn arrive(&mut self, id: u64, datagram: Datagram) {
        if self.peer(id).is_none_or(|peer| peer == datagram.from) {
            self.deliver(id, datagram);
        }
    }

    /// 外へ送った伝文が届かなかった。
    pub fn bounce(&mut self, id: u64, why: Unreached) {
        if let Some(inbox) = self.inboxes.get_mut(&id) {
            inbox.failed = Some(why);
        }
    }

    /// ソケット `id` がまだあるか。
    #[must_use]
    pub fn open_still(&self, id: u64) -> bool {
        self.inboxes.contains_key(&id)
    }

    /// 運ぶ伝文があるか、返事の来うるソケットがあるか。
    #[must_use]
    pub fn awaiting(&self) -> bool {
        !self.outbox.is_empty() || self.inboxes.values().any(|inbox| inbox.outside)
    }

    /// 先頭の伝文。
    #[must_use]
    pub fn front(&self, id: u64) -> Option<&Datagram> {
        self.inboxes.get(&id).and_then(|inbox| inbox.queue.front())
    }

    /// 先頭の伝文を取り除く。
    ///
    /// # 契約
    /// - 後: 読んだ分は、4 分の 1 がたまるか空になるまで戻らない @test(sake-net-core inet::datagrams::tests::room_comes_back_in_quarters)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも
    pub fn consume(&mut self, id: u64) {
        let Some(inbox) = self.inboxes.get_mut(&id) else { return };
        let Some(datagram) = inbox.queue.pop_front() else { return };
        let size = cost(datagram.data.len());
        inbox.held = inbox.held.saturating_sub(size);
        inbox.owed = inbox.owed.saturating_add(size);
        if inbox.owed >= ROOM / 4 || inbox.queue.is_empty() {
            inbox.owed = 0;
        }
    }

    /// 向きを閉じる。
    pub fn shutdown(&mut self, id: u64, shut: Shut) {
        if let Some(inbox) = self.inboxes.get_mut(&id) {
            inbox.shut = inbox.shut.and(shut);
        }
    }

    /// 閉じた向き。
    #[must_use]
    pub fn shut(&self, id: u64) -> Shut {
        self.inboxes.get(&id).map(|inbox| inbox.shut).absent(Absent::NotFound, Shut::default())
    }

    /// まだ伝えていない知らせがあるか。
    #[must_use]
    pub fn failed(&self, id: u64) -> bool {
        self.inboxes.get(&id).is_some_and(|inbox| inbox.failed.is_some())
    }
}

#[cfg(test)]
mod tests;
