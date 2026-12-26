//! 伝文のソケット (Linux の AF_UNIX の `SOCK_DGRAM`) の中身。
//!
//! 伝文は一つずつ相手の列に入る。相手を決めた (`connect`) ソケットは、番地の無い送りがその相手へ行き、他からの送りは
//! 断られる。互いを相手にしていないソケットの列は 11 個まで。送り手の持てる量は、実の大きさより必ず大きい量を数え、
//! それが上限に届く使い方は止める。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use std::collections::VecDeque;

use crate::pair::{BUDGET, Shut, charge};
use crate::table::Ready;
use crate::{Answer, Case, Failure, Refusal};

/// 互いを相手にしていない列に、これより多く溜まっていれば待つ (`max_dgram_qlen`)。
const QUEUE: usize = 10;
/// 伝文一つの上限 (`sk_sndbuf - 32`)。
pub(crate) const LARGEST: usize = BUDGET - 32;

/// 届いた伝文。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Letter {
    from: u64,
    /// 送り手が閉じたときの名前。開いている間は `None`。
    gone: Option<Vec<u8>>,
    data: Vec<u8>,
}

/// ソケット一つ。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Mailbox {
    /// 決めた相手 (閉じていても、次の送りまで残る)。
    peer: Option<u64>,
    /// 閉じた相手の名前。
    gone: Vec<u8>,
    letters: VecDeque<Letter>,
    shut: Shut,
    /// 次の呼び出しが一度だけ ECONNRESET。
    reset: bool,
    /// `/proc/net/unix` の状態が接続済み。
    established: bool,
}

/// 受けた伝文。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Received {
    /// 写した長さ。
    pub(crate) copied: usize,
    /// 伝文の全体の長さ。
    pub(crate) full: usize,
    /// 送り手。終わりを読んだのなら `None`。
    pub(crate) from: Option<u64>,
}

/// 伝文のソケットの全て。鍵はソケットの番号。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Mail(BTreeMap<u64, Mailbox>);

impl Mail {
    pub(crate) const fn new() -> Mail {
        Mail(BTreeMap::new())
    }

    /// 相手の無いソケットを置く。
    pub(crate) fn open(&mut self, id: u64) {
        self.0.insert(id, Mailbox::default());
    }

    /// 伝文のソケットか。
    pub(crate) fn holds(&self, id: u64) -> bool {
        self.0.contains_key(&id)
    }

    fn at(&self, id: u64) -> Answer<&Mailbox> {
        self.0.get(&id).ok_or(Failure::Broken("伝文のソケットが無い"))
    }

    fn at_mut(&mut self, id: u64) -> Answer<&mut Mailbox> {
        self.0.get_mut(&id).ok_or(Failure::Broken("伝文のソケットが無い"))
    }

    /// 決めた相手。
    pub(crate) fn peer(&self, id: u64) -> Option<u64> {
        self.0.get(&id).and_then(|one| one.peer)
    }

    /// 閉じた相手の名前。
    pub(crate) fn gone(&self, id: u64) -> Option<Vec<u8>> {
        self.0.get(&id).map(|one| one.gone.clone())
    }

    /// `from` の相手を `to` にする。
    ///
    /// # 契約
    /// - 拒む: `to` が他を相手にしていれば `Refusal::NotPermitted`
    /// - 後: `from` の番地の無い送りは `to` へ行く。相手を替えると、届いていた伝文は捨てる
    ///   @test(sake-files mail::tests::a_new_peer_discards_what_waited)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はどの値でも
    pub(crate) fn connect(&mut self, from: u64, to: u64) -> Answer<()> {
        if self.at(to)?.peer.is_some_and(|other| other != from) {
            return Err(Refusal::NotPermitted.into());
        }
        self.turn(from, Some(to))?;
        self.at_mut(to)?.established = true;
        Ok(())
    }

    /// 相手を外す (`AF_UNSPEC` への `connect`)。
    pub(crate) fn disconnect(&mut self, id: u64) -> Answer<()> {
        self.turn(id, None)
    }

    fn turn(&mut self, from: u64, to: Option<u64>) -> Answer<()> {
        let one = self.at_mut(from)?;
        let old = one.peer;
        one.peer = to;
        one.established = to.is_some();
        if old == to || one.letters.is_empty() {
            return Ok(());
        }
        let Some(old) = old else { return Ok(()) };
        one.letters.clear();
        if let Some(other) = self.0.get_mut(&old)
            && other.peer == Some(from)
        {
            other.reset = true;
        }
        Ok(())
    }

    /// 一度だけ知らせる失敗。
    fn pending(&mut self, id: u64) -> Answer<()> {
        let one = self.at_mut(id)?;
        if one.reset {
            one.reset = false;
            return Err(Refusal::ConnectionReset.into());
        }
        Ok(())
    }

    /// `from` の送って読まれていない量。
    fn charged(&self, from: u64) -> usize {
        let mut sum = 0usize;
        for one in self.0.values() {
            for letter in &one.letters {
                if letter.from == from {
                    sum = sum.saturating_add(charge(letter.data.len()));
                }
            }
        }
        sum
    }

    /// `from` から伝文を送る。`to` が無ければ決めた相手へ。
    ///
    /// # 契約
    /// - 拒む: 相手が無ければ `Refusal::NotConnected`、長すぎれば `Refusal::MessageTooLong`、`ECONNRESET` が残っていれば
    ///   それ、送る向きが閉じているか相手が受けなければ `Refusal::NoReader`、決めた相手が閉じていれば
    ///   `Refusal::ConnectionRefused`、相手が他を相手にしていれば `Refusal::NotPermitted`、列が一杯なら
    ///   `Refusal::WouldBlock`、持てる量に届きうるなら `Failure::Unmeasured`
    /// - 後: 相手の列の後ろに入る @test(sake-files mail::tests::letters_arrive_one_by_one)
    /// - 変える: self
    /// - 失敗: 変えうる self — 残っていた失敗と、閉じた相手を忘れる @test(sake-files mail::tests::a_closed_peer_refuses_once)
    ///
    /// 篩型で絞らない: 番号と内容はどれでも
    pub(crate) fn send(&mut self, from: u64, to: Option<u64>, data: &[u8]) -> Answer<()> {
        let dest = to.or(self.at(from)?.peer).ok_or(Failure::Refused(Refusal::NotConnected))?;
        if data.len() > LARGEST {
            return Err(Refusal::MessageTooLong.into());
        }
        self.pending(from)?;
        if self.at(from)?.shut.write {
            return Err(Refusal::NoReader.into());
        }
        let Some(other) = self.0.get(&dest) else {
            if self.at(from)?.peer == Some(dest) {
                self.turn(from, None)?;
            }
            return Err(Refusal::ConnectionRefused.into());
        };
        if other.peer.is_some_and(|peer| peer != from) {
            return Err(Refusal::NotPermitted.into());
        }
        if other.shut.read {
            return Err(Refusal::NoReader.into());
        }
        if dest != from && other.peer != Some(from) && other.letters.len() > QUEUE {
            return Err(Refusal::WouldBlock.into());
        }
        if self.charged(from).saturating_add(charge(data.len())) > BUDGET {
            return Err(Failure::Unmeasured(Case::FullSocket));
        }
        self.at_mut(dest)?.letters.push_back(Letter { from, gone: None, data: data.to_vec() });
        Ok(())
    }

    /// 先頭の伝文を受ける。`keep` なら列に残し、`waits` は何も無いとき待つ呼び出しか。
    ///
    /// # 契約
    /// - 拒む: `ECONNRESET` が残っていればそれ、何も無ければ `Refusal::WouldBlock` (受ける向きが閉じていて待つ呼び出しなら 0)
    /// - 後: 入るだけを写し、残りは捨てる @test(sake-files mail::tests::letters_arrive_one_by_one)
    /// - 変える: self, out
    /// - 失敗: 変えうる self — 残っていた失敗を忘れる @test(sake-files mail::tests::a_new_peer_discards_what_waited)
    ///
    /// 篩型で絞らない: 長さはどの値でも
    pub(crate) fn receive(&mut self, id: u64, out: &mut [u8], keep: bool, waits: bool) -> Answer<Received> {
        self.pending(id)?;
        let one = self.at_mut(id)?;
        let Some(letter) = one.letters.front() else {
            return if one.shut.read && waits { Ok(Received { copied: 0, full: 0, from: None }) } else { Err(Refusal::WouldBlock.into()) };
        };
        let mut copied = 0usize;
        for (to, from) in out.iter_mut().zip(&letter.data) {
            *to = *from;
            copied = copied.saturating_add(1);
        }
        let got = Received { copied, full: letter.data.len(), from: Some(letter.from) };
        if !keep {
            one.letters.pop_front();
        }
        Ok(got)
    }

    /// 先頭の伝文の送り手が閉じたときの名前。
    pub(crate) fn sender_gone(&self, id: u64) -> Option<Vec<u8>> {
        self.0.get(&id).and_then(|one| one.letters.front()).and_then(|letter| letter.gone.clone())
    }

    /// 先頭の伝文の長さ (`FIONREAD`)。
    pub(crate) fn waiting(&self, id: u64) -> Option<usize> {
        self.0.get(&id).map(|one| one.letters.front().map(|letter| letter.data.len()).absent(Absent::Empty, 0))
    }

    /// 送って読まれていない量の答え (`TIOCOUTQ`)。
    pub(crate) fn unsent(&self, id: u64) -> Answer<usize> {
        if self.charged(id) == 0 { Ok(0) } else { Err(Failure::Unmeasured(Case::FullSocket)) }
    }

    /// 向きを閉じる。相手には伝わらない。
    pub(crate) fn shutdown(&mut self, id: u64, shut: Shut) -> Answer<()> {
        let one = self.at_mut(id)?;
        one.shut = one.shut.and(shut);
        Ok(())
    }

    /// `/proc/net/unix` の、相手にしているソケットの数と、接続済みか。
    pub(crate) fn referred(&self, id: u64) -> Option<(usize, bool)> {
        let one = self.0.get(&id)?;
        Some((self.0.values().filter(|other| other.peer == Some(id)).count(), one.established))
    }

    /// 待たずにできること。
    ///
    /// # 契約
    /// - 拒む: 書けるかが伝文の実の大きさで決まる量なら `Failure::Unmeasured`
    /// - 後: 相手の列が一杯なら書けない @test(sake-files mail::tests::letters_arrive_one_by_one)
    ///
    /// 篩型で絞らない: 番号はどの値でも
    pub(crate) fn ready(&self, id: u64) -> Answer<Ready> {
        let one = self.at(id)?;
        if self.charged(id).saturating_mul(4) > BUDGET {
            return Err(Failure::Unmeasured(Case::FullSocket));
        }
        let full = one.peer.and_then(|peer| self.0.get(&peer)).is_some_and(|other| other.peer != Some(id) && other.letters.len() > QUEUE);
        let Shut { read, write } = one.shut;
        Ok(Ready { read: !one.letters.is_empty() || read, write: !full, ended: read && write, unread: one.reset, banded: !full, shut: read })
    }

    /// `id` の開いたものが無くなった。`name` はその名前。
    pub(crate) fn close(&mut self, id: u64, name: Option<Vec<u8>>) {
        if self.0.remove(&id).is_none() {
            return;
        }
        let name = name.absent(Absent::Unset, Vec::new());
        for one in self.0.values_mut() {
            if one.peer == Some(id) {
                one.gone.clone_from(&name);
            }
            for letter in one.letters.iter_mut().filter(|letter| letter.from == id) {
                letter.gone = Some(name.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests;
