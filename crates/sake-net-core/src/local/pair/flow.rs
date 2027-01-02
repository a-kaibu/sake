//! 組の内容の送り受け。

use super::{truesize, Chunk, Pairs, BUDGET, CHUNK};
use crate::local::{Answer, Trouble};

/// 送った結果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sent {
    /// 相手の列に入った長さ。
    pub length: usize,
    /// 何も入らず、送れなかった開いたものの番号。
    pub unsent: Vec<u64>,
}

/// 読んだ結果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Taken {
    /// 読んだ長さ。
    pub count: usize,
    /// 読んだ内容の運んでいた、開いたものの番号。
    pub carried: Vec<u64>,
}

impl Pairs {
    /// `from` から相手へ送り、入った長さを返す。
    ///
    /// # 契約
    /// - 拒む: 送る向きが閉じているか、相手が受けないか閉じていれば `Trouble::NoReader`、内容があって一つも入らなければ
    ///   `Trouble::WouldBlock`
    /// - 後: 前から、入るだけが相手の列の後ろに塊に分けて入る @test(sake-net-core local::pair::tests::writes_stop_where_linux_stops)
    pub fn send(&mut self, from: u64, data: &[u8]) -> Answer<usize> {
        self.send_carrying(from, data, Vec::new()).map(|sent| sent.length)
    }

    /// `carried` を始めの塊に添えて送る。内容が空なら何も入らず、`carried` を返す。
    ///
    /// # 契約
    /// - 拒む: [`Pairs::send`] と同じ
    /// - 後: 添えた番号は、受け手が始めの塊を読むときに渡る @test(sake-net-core local::pair::tests::what_is_carried_arrives_once)
    ///   読み終えていない塊の実の大きさが上限に届くまで、次の塊を入れる @test(sake-net-core local::pair::tests::writes_stop_where_linux_stops)
    pub fn send_carrying(&mut self, from: u64, data: &[u8], mut carried: Vec<u64>) -> Answer<Sent> {
        let peer = self.open_peer(from)?;
        let other = self.end_mut(peer)?;
        let mut charged = other.charged();
        let mut length = 0usize;
        for chunk in data.chunks(CHUNK) {
            if !other.hosted && charged >= BUDGET {
                break;
            }
            charged = charged.saturating_add(truesize(chunk.len()));
            length = length.saturating_add(chunk.len());
            other.inbox.push_back(Chunk { data: chunk.to_vec(), read: 0, carried: std::mem::take(&mut carried) });
        }
        if length == 0 && !data.is_empty() {
            return Err(Trouble::WouldBlock);
        }
        Ok(Sent { length, unsent: carried })
    }

    /// `from` から相手へ、持てる量に数えずに送る (ホストの相手)。
    ///
    /// # 契約
    /// - 拒む: 送る向きが閉じているか、相手が受けないか閉じていれば `Trouble::NoReader`
    /// - 後: 相手の列の後ろに、塊に分けて入る @test(sake-files hosted::tests::a_host_answers_a_guest)
    pub fn deliver(&mut self, from: u64, data: &[u8]) -> Answer<()> {
        let peer = self.open_peer(from)?;
        let other = self.end_mut(peer)?;
        for chunk in data.chunks(CHUNK) {
            other.inbox.push_back(Chunk { data: chunk.to_vec(), read: 0, carried: Vec::new() });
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
    /// - 後: 読んだ長さ。塊をまたいで `out` に入るだけで、開いたものを運ぶ塊を読んだら、そこで終わる
    ///   @test(sake-net-core local::pair::tests::what_is_sent_arrives_in_order) @test(sake-net-core local::pair::tests::what_is_carried_arrives_once)
    pub fn take(&mut self, at: u64, out: &mut [u8]) -> Answer<Taken> {
        let mut done = 0usize;
        loop {
            let ended = Taken { count: done, carried: Vec::new() };
            let Some(rest) = out.get_mut(done..) else { return Ok(ended) };
            let count = match self.look(at, rest) {
                Ok(count) => count,
                Err(_) if done > 0 => return Ok(ended),
                Err(failure @ Trouble::ConnectionReset) => {
                    self.end_mut(at)?.reset = false;
                    return Err(failure);
                }
                Err(failure) => return Err(failure),
            };
            if count == 0 {
                return Ok(ended);
            }
            let end = self.end_mut(at)?;
            let mut carried = Vec::new();
            if let Some(chunk) = end.inbox.front_mut() {
                chunk.read = chunk.read.saturating_add(count);
                carried = std::mem::take(&mut chunk.carried);
                if chunk.read >= chunk.data.len() {
                    end.inbox.pop_front();
                }
            }
            done = done.saturating_add(count);
            if !carried.is_empty() {
                return Ok(Taken { count: done, carried });
            }
        }
    }

    /// 届いている内容を、塊をまたいで写す。読んだことにはしない。
    ///
    /// # 契約
    /// - 拒む: [`Pairs::look`] と同じ
    /// - 後: 写した長さ @test(sake-net-core local::pair::tests::what_is_sent_arrives_in_order)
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
}
