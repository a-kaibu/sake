//! つながった流れのソケットの組 (Linux の AF_UNIX) の中身。
//!
//! Linux は書いた内容を塊 (skb) に分けて相手の列に入れ、読めない番地に当たると、その塊は読まなかったことになる。送り側が
//! 待ち始める量は塊の実の大きさの合計で決まるので、実の大きさより必ず大きい量を数え、それが上限に届く使い方は止める。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use std::collections::VecDeque;

use super::{Answer, Ready, Shut, SocketLink, Trouble};

/// 送り側の持てる量の上限 (`sk_sndbuf` の既定)。
pub(super) const BUDGET: usize = 212_992;
/// 塊一つの内容の上限 (`SKB_MAX_HEAD(0) + UNIX_SKB_FRAGS_SZ`)。
pub const CHUNK: usize = 36_544;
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

    /// `id` の向きを閉じる。開いている相手は、入れ替えた向きが閉じる。
    ///
    /// # 契約
    /// - 後: 送る向きを閉じれば相手は終わりを読み、受ける向きを閉じれば相手の送りは断られる @test(sake-net-core local::pair::tests::a_shut_direction_stays_shut)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも
    pub fn shutdown(&mut self, id: u64, shut: Shut) -> Answer<()> {
        let end = self.end_mut(id)?;
        end.shut = end.shut.and(shut);
        let peer = end.peer;
        if let Some(other) = self.0.get_mut(&peer) {
            other.shut = other.shut.and(shut.mirrored());
        }
        Ok(())
    }

    /// 届いている内容を、塊をまたいで写す。読んだことにはしない。
    ///
    /// # 契約
    /// - 拒む: [`Pairs::look`] と同じ
    /// - 後: 写した長さ @test(sake-net-core local::pair::tests::what_is_sent_arrives_in_order)
    /// - 変える: out
    ///
    /// 篩型で絞らない: 長さはどの値でも
    pub fn peek(&self, at: u64, out: &mut [u8]) -> Answer<usize> {
        let end = self.end(at)?;
        if end.inbox.is_empty() {
            return self.look(at, out);
        }
        let waiting = end.inbox.iter().flat_map(|chunk| chunk.data.iter().skip(chunk.read));
        let mut count = 0usize;
        for (to, from) in out.iter_mut().zip(waiting) {
            *to = *from;
            count = count.saturating_add(1);
        }
        Ok(count)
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

    /// `from` から相手へ送る。
    ///
    /// # 契約
    /// - 拒む: 送る向きが閉じているか、相手が受けないか閉じていれば `Trouble::NoReader`、持てる量に届きうるなら `Trouble::Unmeasured`
    /// - 後: 相手の列の後ろに、塊に分けて入る @test(sake-net-core local::pair::tests::what_is_sent_arrives_in_order)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号と内容はどれでも
    pub fn send(&mut self, from: u64, data: &[u8]) -> Answer<()> {
        let peer = self.open_peer(from)?;
        let other = self.end_mut(peer)?;
        let added = data.chunks(CHUNK).fold(0usize, |sum, chunk| sum.saturating_add(charge(chunk.len())));
        if other.charged().saturating_add(added) > BUDGET {
            return Err(Trouble::Unmeasured);
        }
        for chunk in data.chunks(CHUNK) {
            other.inbox.push_back(Chunk { data: chunk.to_vec(), read: 0 });
        }
        Ok(())
    }

    /// `from` から相手へ、持てる量に数えずに送る (ホストの相手)。
    ///
    /// # 契約
    /// - 拒む: 送る向きが閉じているか、相手が受けないか閉じていれば `Trouble::NoReader`
    /// - 後: 相手の列の後ろに、塊に分けて入る @test(sake-files hosted::tests::a_host_answers_a_guest)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号と内容はどれでも
    pub fn deliver(&mut self, from: u64, data: &[u8]) -> Answer<()> {
        let peer = self.open_peer(from)?;
        let other = self.end_mut(peer)?;
        for chunk in data.chunks(CHUNK) {
            other.inbox.push_back(Chunk { data: chunk.to_vec(), read: 0 });
        }
        Ok(())
    }

    /// `from` から送れる相手。
    fn open_peer(&self, from: u64) -> Answer<u64> {
        let end = self.end(from)?;
        let peer = end.peer;
        if end.hung || end.shut.write || self.0.get(&peer).is_some_and(|other| other.shut.read) {
            return Err(Trouble::NoReader);
        }
        Ok(peer)
    }

    /// 先頭の塊の残りを写す。読んだことにはしない。
    ///
    /// # 契約
    /// - 拒む: 何も無くて相手が開いていれば `Trouble::WouldBlock`、読み残して閉じられていれば `Trouble::ConnectionReset`
    /// - 後: 写した長さ。相手が閉じるか受ける向きを閉じて何も無ければ 0 @test(sake-net-core local::pair::tests::what_is_sent_arrives_in_order)
    /// - 変える: out
    ///
    /// 篩型で絞らない: 長さはどの値でも
    pub fn look(&self, at: u64, out: &mut [u8]) -> Answer<usize> {
        let end = self.end(at)?;
        if out.is_empty() {
            return Ok(0);
        }
        let Some(chunk) = end.inbox.front() else {
            return match (end.reset, end.hung || end.shut.read) {
                (true, _) => Err(Trouble::ConnectionReset),
                (false, true) => Ok(0),
                (false, false) => Err(Trouble::WouldBlock),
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
    /// - 拒む: [`Pairs::look`] と同じ。`Trouble::ConnectionReset` は一度だけ
    /// - 後: 読んだ長さ。塊をまたいで `out` に入るだけ @test(sake-net-core local::pair::tests::what_is_sent_arrives_in_order)
    /// - 変える: self, out
    ///
    /// 篩型で絞らない: 長さはどの値でも
    pub fn take(&mut self, at: u64, out: &mut [u8]) -> Answer<usize> {
        let mut done = 0usize;
        loop {
            let Some(rest) = out.get_mut(done..) else { return Ok(done) };
            let count = match self.look(at, rest) {
                Ok(count) => count,
                Err(_) if done > 0 => return Ok(done),
                Err(failure @ Trouble::ConnectionReset) => {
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

    /// まだ知らせていない切断があれば、知らせたことにして `true` (`SO_ERROR`)。
    ///
    /// # 契約
    /// - 後: 同じ切断は二度知らせない @test(sake-net-core local::pair::tests::a_reset_is_taken_once)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも
    pub fn fault(&mut self, id: u64) -> bool {
        self.0.get_mut(&id).is_some_and(|end| std::mem::take(&mut end.reset))
    }

    /// つながりの様子。
    #[must_use]
    pub fn link(&self, id: u64) -> SocketLink {
        match self.0.get(&id) {
            None => SocketLink::Alone,
            Some(end) if end.hung => SocketLink::Cut,
            Some(_) => SocketLink::Joined,
        }
    }

    /// 読んでいない長さ。
    #[must_use]
    pub fn waiting(&self, id: u64) -> Option<usize> {
        self.0.get(&id).map(End::waiting)
    }

    /// 送って相手がまだ読んでいない量の答え (`TIOCOUTQ`)。
    pub fn unsent(&self, id: u64) -> Answer<usize> {
        let end = self.end(id)?;
        if end.hung || self.end(end.peer)?.inbox.is_empty() { Ok(0) } else { Err(Trouble::Unmeasured) }
    }

    /// 待たずにできること。
    ///
    /// # 契約
    /// - 拒む: 書けるかが塊の実の大きさで決まる量なら `Trouble::Unmeasured`
    /// - 後: 相手が閉じれば、読めて書けて切れている @test(sake-net-core local::pair::tests::a_closed_peer_is_reported_once)
    ///
    /// 篩型で絞らない: 番号はどの値でも
    pub fn ready(&self, id: u64) -> Answer<Ready> {
        let end = self.end(id)?;
        if !end.hung && self.end(end.peer)?.charged().saturating_mul(4) > BUDGET {
            return Err(Trouble::Unmeasured);
        }
        let shut = if end.hung { Shut { read: true, write: true } } else { end.shut };
        Ok(Ready { read: !end.inbox.is_empty() || shut.read, write: true, ended: shut.read && shut.write, unread: end.reset, banded: true, shut: shut.read })
    }

    /// `id` の相手の名前。組でなければ `None`。`live` は開いている相手の名前。
    #[must_use]
    pub fn peer_name(&self, id: u64, live: impl Fn(u64) -> Option<Vec<u8>>) -> Option<Vec<u8>> {
        let end = self.0.get(&id)?;
        Some(if end.hung { end.gone.clone() } else { live(end.peer).absent(Absent::NotFound, Vec::new()) })
    }

    /// 受け付ける前に無くなった `id`: 相手は、次の読みで ECONNRESET を知る。
    pub fn abandon(&mut self, id: u64, name: Option<Vec<u8>>) {
        let peer = self.0.get(&id).map(|end| end.peer);
        self.leave(id, name);
        if let Some(end) = peer.and_then(|peer| self.0.get_mut(&peer)) {
            end.reset = true;
        }
    }

    /// `id` の開いたものが無くなった。`name` はその名前。
    pub fn leave(&mut self, id: u64, name: Option<Vec<u8>>) {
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
