//! つながった流れのソケットの組 (Linux の AF_UNIX) の中身。
//!
//! Linux は書いた内容を塊 (skb) に分けて相手の列に入れ、読めない番地に当たると、その塊は読まなかったことになる。送り側が
//! 待ち始める量は、塊の実の大きさ ([`truesize`]) の合計が送り側の上限に届くかで決まる。

use sake_ordered::BTreeMap;
use std::collections::VecDeque;

use super::{Answer, Shut, Trouble};

mod ask;
mod flow;
mod truesize;

pub use self::flow::{Sent, Taken};
pub use self::truesize::truesize;

/// 送り側の持てる量の上限 (`sk_sndbuf` の既定)。
pub(super) const BUDGET: usize = 212_992;
/// 塊一つの内容の上限 (`SKB_MAX_HEAD(0) + UNIX_SKB_FRAGS_SZ`)。
pub const CHUNK: usize = 36_544;
/// 伝文一つに数える、内容の他にかかる量より大きい値。
const OVERHEAD: usize = 1024;

/// 塊。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Chunk {
    data: Vec<u8>,
    /// 読み終えた長さ。
    read: usize,
    /// この塊に添えて渡す、開いたものの番号 (`SCM_RIGHTS`)。初めて読むときに受け手へ移る。
    carried: Vec<u64>,
}

/// `len` バイトの伝文に数える量 (実の大きさより大きい)。
pub(super) const fn charge(len: usize) -> usize {
    len.saturating_mul(2).saturating_add(OVERHEAD)
}

/// つなぐ二つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ends {
    /// つなぐ側。
    pub first: u64,
    /// 相手。
    pub second: u64,
}

/// 組の片方。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct End {
    peer: u64,
    /// 届いていて、読んでいない塊。
    inbox: VecDeque<Chunk>,
    /// 相手が閉じた。
    hung: bool,
    /// 閉じた向き (`shutdown`)。
    shut: Shut,
    /// 閉じた相手の名前。
    gone: Vec<u8>,
    /// 相手が、届いた内容を読み残して閉じた (次の読みが一度だけ ECONNRESET)。
    reset: bool,
    /// ホストが持つ端。ホストは届いた内容をすぐに読むので、持てる量の上限が無い。
    hosted: bool,
}

impl End {
    fn waiting(&self) -> usize {
        self.inbox.iter().fold(0, |sum, chunk| sum.saturating_add(chunk.data.len().saturating_sub(chunk.read)))
    }

    fn charged(&self) -> usize {
        self.inbox.iter().fold(0, |sum, chunk| sum.saturating_add(truesize(chunk.data.len())))
    }
}

/// つながった組の全て。鍵はソケットの番号。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pairs(BTreeMap<u64, End>);

impl Pairs {
    /// 組が一つも無い状態。
    #[must_use]
    pub const fn new() -> Pairs {
        Pairs(BTreeMap::new())
    }

    /// 二つのソケットをつなぐ。`shut` は一つ目が、つながる前に閉じた向き。
    pub fn join(&mut self, ends: Ends, shut: Shut) {
        let Ends { first, second } = ends;
        self.0.insert(first, End { peer: second, shut, ..End::default() });
        self.0.insert(second, End { peer: first, ..End::default() });
    }

    /// `id` をホストの持つ端にする。
    ///
    /// # 契約
    /// - 拒む: 組が無ければ `Trouble::Broken`
    /// - 後: 相手は、上限なしに送れる @test(sake-files hosted::tests::a_guest_sends_a_host_more_than_the_budget)
    pub fn host(&mut self, id: u64) -> Answer<()> {
        self.end_mut(id)?.hosted = true;
        Ok(())
    }

    /// `id` の向きを閉じる。開いている相手は、入れ替えた向きが閉じる。
    ///
    /// # 契約
    /// - 後: 送る向きを閉じれば相手は終わりを読み、受ける向きを閉じれば相手の送りは断られる @test(sake-net-core local::pair::tests::a_shut_direction_stays_shut)
    pub fn shutdown(&mut self, id: u64, shut: Shut) -> Answer<()> {
        let end = self.end_mut(id)?;
        end.shut = end.shut.and(shut);
        let peer = end.peer;
        if let Some(other) = self.0.get_mut(&peer) {
            other.shut = other.shut.and(shut.mirrored());
        }
        Ok(())
    }

    /// つながったことのあるソケットか。
    #[must_use]
    pub fn holds(&self, id: u64) -> bool {
        self.0.contains_key(&id)
    }

    fn end(&self, id: u64) -> Answer<&End> {
        self.0.get(&id).ok_or(Trouble::Broken("組が無い"))
    }

    fn end_mut(&mut self, id: u64) -> Answer<&mut End> {
        self.0.get_mut(&id).ok_or(Trouble::Broken("組が無い"))
    }

    /// まだ知らせていない切断があれば、知らせたことにして `true` (`SO_ERROR`)。
    ///
    /// # 契約
    /// - 後: 同じ切断は二度知らせない @test(sake-net-core local::pair::tests::a_reset_is_taken_once)
    pub fn fault(&mut self, id: u64) -> bool {
        self.0.get_mut(&id).is_some_and(|end| std::mem::take(&mut end.reset))
    }

    /// 開いたもの `id` が、届く途中の内容に添えられている数。
    #[must_use]
    pub fn in_flight(&self, id: u64) -> usize {
        let mut found = 0usize;
        for end in self.0.values() {
            for chunk in &end.inbox {
                for carried in &chunk.carried {
                    found = found.saturating_add(usize::from(*carried == id));
                }
            }
        }
        found
    }

    /// `id` へ届く途中の内容が、開いたものを運んでいるか。
    #[must_use]
    pub fn carrying(&self, id: u64) -> bool {
        self.0.get(&id).is_some_and(|end| end.inbox.iter().any(|chunk| !chunk.carried.is_empty()))
    }

    /// `id` の次に読む塊が、開いたものを運んでいるか。
    #[must_use]
    pub fn front_carries(&self, id: u64) -> bool {
        self.0.get(&id).and_then(|end| end.inbox.front()).is_some_and(|chunk| !chunk.carried.is_empty())
    }

    /// 受け付ける前に無くなった `id`: 相手は、次の読みで ECONNRESET を知る。届かなくなった開いたものを返す。
    pub fn abandon(&mut self, id: u64, name: Option<Vec<u8>>) -> Vec<u64> {
        let peer = self.0.get(&id).map(|end| end.peer);
        let dropped = self.leave(id, name);
        if let Some(end) = peer.and_then(|peer| self.0.get_mut(&peer)) {
            end.reset = true;
        }
        dropped
    }

    /// `id` の開いたものが無くなった。`name` はその名前。読まれなかった内容の運んでいた開いたものを返す。
    pub fn leave(&mut self, id: u64, name: Option<Vec<u8>>) -> Vec<u64> {
        let Some(gone) = self.0.remove(&id) else { return Vec::new() };
        if let Some(peer) = self.0.get_mut(&gone.peer) {
            peer.hung = true;
            if let Some(name) = name {
                peer.gone = name;
            }
            peer.reset |= !gone.inbox.is_empty();
        }
        gone.inbox.into_iter().flat_map(|chunk| chunk.carried).collect()
    }
}

#[cfg(test)]
mod tests;
