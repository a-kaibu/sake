//! つながった流れのソケットの組 (Linux の AF_UNIX) の中身。
//!
//! Linux は書いた内容を塊 (skb) に分けて相手の列に入れ、読めない番地に当たると、その塊は読まなかったことになる。送り側が
//! 待ち始める量は塊の実の大きさの合計で決まるので、実の大きさより必ず大きい量を数え、それが上限に届く使い方は止める。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use std::collections::VecDeque;

use crate::shown::SocketLink;
use crate::table::Ready;
use crate::{Answer, Case, Failure, Refusal};

/// 送り側の持てる量の上限 (`sk_sndbuf` の既定)。
const BUDGET: usize = 212_992;
/// 塊一つの内容の上限 (`SKB_MAX_HEAD(0) + UNIX_SKB_FRAGS_SZ`)。
pub(crate) const CHUNK: usize = 36_544;
/// 塊一つの、内容の他にかかる量より大きい値。
const OVERHEAD: usize = 1024;

/// 塊。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Chunk {
    data: Vec<u8>,
    /// 読み終えた長さ。
    read: usize,
}

/// `len` バイトの塊に数える量 (実の大きさより大きい)。
const fn charge(len: usize) -> usize {
    len.saturating_mul(2).saturating_add(OVERHEAD)
}

/// 組の片方。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct End {
    peer: u64,
    /// 届いていて、読んでいない塊。
    inbox: VecDeque<Chunk>,
    /// 相手が閉じた。
    hung: bool,
    /// 閉じた相手の名前。
    gone: Vec<u8>,
    /// 相手が、届いた内容を読み残して閉じた (次の読みが一度だけ ECONNRESET)。
    reset: bool,
}

impl End {
    fn waiting(&self) -> usize {
        self.inbox.iter().fold(0, |sum, chunk| sum.saturating_add(chunk.data.len().saturating_sub(chunk.read)))
    }

    fn charged(&self) -> usize {
        self.inbox.iter().fold(0, |sum, chunk| sum.saturating_add(charge(chunk.data.len())))
    }
}

/// つながった組の全て。鍵はソケットの番号。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Pairs(BTreeMap<u64, End>);

impl Pairs {
    pub(crate) const fn new() -> Pairs {
        Pairs(BTreeMap::new())
    }

    /// 二つのソケットをつなぐ。
    pub(crate) fn join(&mut self, ends: [u64; 2]) {
        let [first, second] = ends;
        self.0.insert(first, End { peer: second, ..End::default() });
        self.0.insert(second, End { peer: first, ..End::default() });
    }

    /// つながったことのあるソケットか。
    pub(crate) fn holds(&self, id: u64) -> bool {
        self.0.contains_key(&id)
    }

    fn end(&self, id: u64) -> Answer<&End> {
        self.0.get(&id).ok_or(Failure::Broken("組が無い"))
    }

    fn end_mut(&mut self, id: u64) -> Answer<&mut End> {
        self.0.get_mut(&id).ok_or(Failure::Broken("組が無い"))
    }

    /// `from` から相手へ送る。
    ///
    /// # 契約
    /// - 拒む: 相手が閉じていれば `Refusal::NoReader`、持てる量に届きうるなら `Failure::Unmeasured`
    /// - 後: 相手の列の後ろに、塊に分けて入る @test(sake-files pair::tests::what_is_sent_arrives_in_order)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号と内容はどれでも
    pub(crate) fn send(&mut self, from: u64, data: &[u8]) -> Answer<()> {
        let end = self.end(from)?;
        if end.hung {
            return Err(Refusal::NoReader.into());
        }
        let peer = end.peer;
        let other = self.end_mut(peer)?;
        let added = data.chunks(CHUNK).fold(0usize, |sum, chunk| sum.saturating_add(charge(chunk.len())));
        if other.charged().saturating_add(added) > BUDGET {
            return Err(Failure::Unmeasured(Case::FullSocket));
        }
        for chunk in data.chunks(CHUNK) {
            other.inbox.push_back(Chunk { data: chunk.to_vec(), read: 0 });
        }
        Ok(())
    }

    /// 先頭の塊の残りを写す。読んだことにはしない。
    ///
    /// # 契約
    /// - 拒む: 何も無くて相手が開いていれば `Refusal::WouldBlock`、読み残して閉じられていれば `Refusal::ConnectionReset`
    /// - 後: 写した長さ。相手が閉じて何も無ければ 0 @test(sake-files pair::tests::what_is_sent_arrives_in_order)
    /// - 変える: out
    ///
    /// 篩型で絞らない: 長さはどの値でも
    pub(crate) fn look(&self, at: u64, out: &mut [u8]) -> Answer<usize> {
        let end = self.end(at)?;
        if out.is_empty() {
            return Ok(0);
        }
        let Some(chunk) = end.inbox.front() else {
            return match (end.reset, end.hung) {
                (true, _) => Err(Refusal::ConnectionReset.into()),
                (false, true) => Ok(0),
                (false, false) => Err(Refusal::WouldBlock.into()),
            };
        };
        let mut count = 0usize;
        for (to, from) in out.iter_mut().zip(chunk.data.iter().skip(chunk.read)) {
            *to = *from;
            count = count.saturating_add(1);
        }
        Ok(count)
    }

    /// 前から読む。
    ///
    /// # 契約
    /// - 拒む: [`Pairs::look`] と同じ。`Refusal::ConnectionReset` は一度だけ
    /// - 後: 読んだ長さ。塊をまたいで `out` に入るだけ @test(sake-files pair::tests::what_is_sent_arrives_in_order)
    /// - 変える: self, out
    ///
    /// 篩型で絞らない: 長さはどの値でも
    pub(crate) fn take(&mut self, at: u64, out: &mut [u8]) -> Answer<usize> {
        let mut done = 0usize;
        loop {
            let Some(rest) = out.get_mut(done..) else { return Ok(done) };
            let count = match self.look(at, rest) {
                Ok(count) => count,
                Err(_) if done > 0 => return Ok(done),
                Err(failure @ Failure::Refused(Refusal::ConnectionReset)) => {
                    self.end_mut(at)?.reset = false;
                    return Err(failure);
                }
                Err(failure) => return Err(failure),
            };
            if count == 0 {
                return Ok(done);
            }
            let end = self.end_mut(at)?;
            if let Some(chunk) = end.inbox.front_mut() {
                chunk.read = chunk.read.saturating_add(count);
                if chunk.read >= chunk.data.len() {
                    end.inbox.pop_front();
                }
            }
            done = done.saturating_add(count);
        }
    }

    /// つながりの様子。
    pub(crate) fn link(&self, id: u64) -> SocketLink {
        match self.0.get(&id) {
            None => SocketLink::Alone,
            Some(end) if end.hung => SocketLink::Cut,
            Some(_) => SocketLink::Joined,
        }
    }

    /// 読んでいない長さ。
    pub(crate) fn waiting(&self, id: u64) -> Option<usize> {
        self.0.get(&id).map(End::waiting)
    }

    /// 送って相手がまだ読んでいない量の答え (`TIOCOUTQ`)。
    pub(crate) fn unsent(&self, id: u64) -> Answer<usize> {
        let end = self.end(id)?;
        if end.hung || self.end(end.peer)?.inbox.is_empty() { Ok(0) } else { Err(Failure::Unmeasured(Case::FullSocket)) }
    }

    /// 待たずにできること。
    ///
    /// # 契約
    /// - 拒む: 書けるかが塊の実の大きさで決まる量なら `Failure::Unmeasured`
    /// - 後: 相手が閉じれば、読めて書けて切れている @test(sake-files pair::tests::a_closed_peer_is_reported_once)
    ///
    /// 篩型で絞らない: 番号はどの値でも
    pub(crate) fn ready(&self, id: u64) -> Answer<Ready> {
        let end = self.end(id)?;
        if !end.hung && self.end(end.peer)?.charged().saturating_mul(4) > BUDGET {
            return Err(Failure::Unmeasured(Case::FullSocket));
        }
        Ok(Ready { read: !end.inbox.is_empty() || end.hung, write: true, ended: end.hung, unread: end.reset, banded: true, shut: end.hung })
    }

    /// `id` の相手の名前。組でなければ `None`。`live` は開いている相手の名前。
    pub(crate) fn peer_name(&self, id: u64, live: impl Fn(u64) -> Option<Vec<u8>>) -> Option<Vec<u8>> {
        let end = self.0.get(&id)?;
        Some(if end.hung { end.gone.clone() } else { live(end.peer).absent(Absent::NotFound, Vec::new()) })
    }

    /// 受け付ける前に無くなった `id`: 相手は、次の読みで ECONNRESET を知る。
    pub(crate) fn abandon(&mut self, id: u64, name: Option<Vec<u8>>) {
        let peer = self.0.get(&id).map(|end| end.peer);
        self.leave(id, name);
        if let Some(end) = peer.and_then(|peer| self.0.get_mut(&peer)) {
            end.reset = true;
        }
    }

    /// `id` の開いたものが無くなった。`name` はその名前。
    pub(crate) fn leave(&mut self, id: u64, name: Option<Vec<u8>>) {
        let Some(gone) = self.0.remove(&id) else { return };
        if let Some(peer) = self.0.get_mut(&gone.peer) {
            peer.hung = true;
            if let Some(name) = name {
                peer.gone = name;
            }
            peer.reset |= !gone.inbox.is_empty();
        }
    }
}

#[cfg(test)]
mod tests;
