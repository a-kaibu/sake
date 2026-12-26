//! つながった TCP の流れ。
//!
//! 同じ機械の中では、送った内容はすぐ相手に届く。`AF_UNIX` の組と違うのは、受ける向きを閉じても相手の送りは届くこと、
//! 相手が閉じた後の一度目の送りは成功して次から断られること、読み残して閉じられると一度だけ `ECONNRESET` になること。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;
use std::collections::VecDeque;

use crate::local::{Answer, Ends, Ready, Shut, Trouble};

/// 読まれないまま送れる量。Linux の既定の自動調整でループバックに送れるのはおよそ 3.9 MB。
pub const CAPACITY: usize = 4 << 20;

/// 相手の様子。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
enum Fate {
    /// つながっている。
    #[default]
    #[save(1)]
    Open,
    /// 相手は閉じた。次の送りは成功し、切れる。
    #[save(2)]
    Left,
    /// 切れて、知らせていない失敗がある。
    #[save(3)]
    Reset,
    /// 閉じた相手への送りで切れて、知らせていない失敗がある。
    #[save(4)]
    Piped,
    /// 切れた。
    #[save(5)]
    Broken,
}

/// 流れの片方。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
struct End {
    #[save(1)]
    peer: u64,
    #[save(2)]
    inbox: VecDeque<u8>,
    /// 自分で閉じた向き。
    #[save(3)]
    shut: Shut,
    /// 相手の送りが終わった (FIN を受けた)。
    #[save(4)]
    finished: bool,
    /// 相手より先に、自分の送りを終えた。
    #[save(5)]
    first: bool,
    /// 終わりを読んだ。
    #[save(6)]
    seen: bool,
    #[save(7)]
    fate: Fate,
}

impl End {
    /// 読む側が終わりに達しうるか。
    const fn over(&self) -> bool {
        self.finished || self.shut.read
    }

    /// TCP の状態が閉じたか。
    const fn closed(&self) -> bool {
        matches!(self.fate, Fate::Reset | Fate::Piped | Fate::Broken) || (self.finished && self.shut.write)
    }
}

/// 表に並ぶ接続の段階。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// どちらも送れる。
    Established,
    /// 自分の送りを終え、相手の終わりを待っている。
    FinWait2,
    /// 相手の終わりが届き、自分はまだ送れる。
    CloseWait,
}

/// 閉じた知らせが相手へ届いたもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrived {
    /// 終わり (FIN)。
    End,
    /// 切断 (RST)。
    Reset,
}

/// ソケットを閉じた結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parting {
    /// 先に閉じた側なので、番地と port が残る。
    pub lingers: bool,
    /// 相手の終わりが先に届いていた。
    pub finished: bool,
    /// 相手と、届いたもの。
    pub told: (u64, Arrived),
}

/// つながった流れの全て。鍵はソケットの番号。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
#[save(transparent)]
pub struct Streams(BTreeMap<u64, End>);

impl Streams {
    /// 流れが一つも無い状態。
    #[must_use]
    pub const fn new() -> Streams {
        Streams(BTreeMap::new())
    }

    /// 二つのソケットをつなぐ。
    pub fn join(&mut self, ends: Ends) {
        let Ends { first, second } = ends;
        self.0.insert(first, End { peer: second, ..End::default() });
        self.0.insert(second, End { peer: first, ..End::default() });
    }

    /// つながったことのあるソケットか。
    #[must_use]
    pub fn holds(&self, id: u64) -> bool {
        self.0.contains_key(&id)
    }

    fn at(&self, id: u64) -> Answer<&End> {
        self.0.get(&id).ok_or(Trouble::Broken("流れが無い"))
    }

    fn at_mut(&mut self, id: u64) -> Answer<&mut End> {
        self.0.get_mut(&id).ok_or(Trouble::Broken("流れが無い"))
    }

    /// 送る。入った長さを返す。
    ///
    /// # 契約
    /// - 拒む: 送る向きを閉じたか切れていれば `Trouble::NoReader`、知らせていない切断があれば一度だけ
    ///   `Trouble::ConnectionReset`、相手の列が一杯なら `Trouble::WouldBlock`
    /// - 後: 相手の列の後ろに、空きの分だけ入る @test(sake-net-core inet::streams::tests::what_is_sent_arrives_in_order)
    /// - 変える: self
    /// - 失敗: 変えうる self — 知らせた切断を忘れる @test(sake-net-core inet::streams::tests::closing_with_unread_data_resets)
    ///
    /// 篩型で絞らない: 番号と内容はどれでも
    pub fn send(&mut self, from: u64, data: &[u8]) -> Answer<usize> {
        let end = self.at_mut(from)?;
        if end.fate == Fate::Reset {
            end.fate = Fate::Broken;
            return Err(Trouble::ConnectionReset);
        }
        if end.fate == Fate::Piped {
            end.fate = Fate::Broken;
            return Err(Trouble::NoReader);
        }
        if end.shut.write || end.fate == Fate::Broken {
            return Err(Trouble::NoReader);
        }
        let peer = end.peer;
        if end.fate == Fate::Left {
            // (閉じた相手は切断を返す。今の送りは成功している)
            end.fate = Fate::Piped;
            return Ok(data.len());
        }
        let other = self.at_mut(peer)?;
        let room = CAPACITY.saturating_sub(other.inbox.len());
        if room == 0 && !data.is_empty() {
            return Err(Trouble::WouldBlock);
        }
        let taken = data.len().min(room);
        other.inbox.extend(data.iter().take(taken));
        Ok(taken)
    }

    /// 前から写す。読んだことにはしない。
    ///
    /// # 契約
    /// - 拒む: 何も無く、切断を知らせていなければ一度の `Trouble::ConnectionReset`、相手が開いていれば `Trouble::WouldBlock`
    /// - 後: 写した長さ。終わりなら 0 @test(sake-net-core inet::streams::tests::what_is_sent_arrives_in_order)
    /// - 変える: out
    ///
    /// 篩型で絞らない: 長さはどの値でも
    pub fn peek(&self, at: u64, out: &mut [u8]) -> Answer<usize> {
        let end = self.at(at)?;
        if out.is_empty() {
            return Ok(0);
        }
        if end.inbox.is_empty() {
            return match end.fate {
                Fate::Reset => Err(Trouble::ConnectionReset),
                _ if end.over() || matches!(end.fate, Fate::Piped | Fate::Broken) => Ok(0),
                Fate::Open | Fate::Left | Fate::Piped | Fate::Broken => Err(Trouble::WouldBlock),
            };
        }
        let mut count = 0usize;
        for (to, from) in out.iter_mut().zip(&end.inbox) {
            *to = *from;
            count = count.saturating_add(1);
        }
        Ok(count)
    }

    /// 前から読む。
    ///
    /// # 契約
    /// - 拒む: [`Streams::peek`] と同じ。`Trouble::ConnectionReset` は一度だけ
    /// - 後: 読んだ分は列から無くなる @test(sake-net-core inet::streams::tests::what_is_sent_arrives_in_order)
    /// - 変える: self, out
    ///
    /// 篩型で絞らない: 長さはどの値でも
    pub fn take(&mut self, at: u64, out: &mut [u8]) -> Answer<usize> {
        let out_is_empty = out.is_empty();
        let got = self.peek(at, out);
        let end = self.at_mut(at)?;
        match got {
            Ok(count) => {
                end.seen |= count == 0 && !out_is_empty && end.finished;
                end.inbox.drain(..count.min(end.inbox.len()));
            }
            Err(Trouble::ConnectionReset) => end.fate = Fate::Broken,
            Err(_) => {}
        }
        got
    }

    /// 向きを閉じる。送る向きを閉じると、相手は終わりを読む。
    ///
    /// # 契約
    /// - 後: 閉じた向きは閉じたまま @test(sake-net-core inet::streams::tests::a_shut_reader_still_receives)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも
    pub fn shutdown(&mut self, id: u64, shut: Shut) -> Answer<()> {
        let end = self.at_mut(id)?;
        end.first |= shut.write && !end.finished;
        end.shut = end.shut.and(shut);
        let peer = end.peer;
        if shut.write
            && let Some(other) = self.0.get_mut(&peer)
        {
            other.finished = true;
        }
        Ok(())
    }

    /// 切れた相手へ送ったか (送りで切断が返った)。
    #[must_use]
    pub fn refused_by(&self, id: u64) -> Option<u64> {
        self.0.get(&id).filter(|end| end.fate == Fate::Piped).map(|end| end.peer)
    }

    /// `id` の開いたものが無くなった。読み残していれば、相手は切断される。
    ///
    /// # 契約
    /// - 後: 先に送りを終えて、読み残しも切断も無ければ番地と port が残る
    ///   @test(sake-net-core inet::streams::tests::only_the_side_that_closed_first_lingers)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (つながっていなければ `None`)
    pub fn close(&mut self, id: u64) -> Option<Parting> {
        let gone = self.0.remove(&id)?;
        let unread = !gone.inbox.is_empty();
        if let Some(other) = self.0.get_mut(&gone.peer) {
            other.finished = true;
            if other.fate == Fate::Open {
                other.fate = if unread { Fate::Reset } else { Fate::Left };
            }
        }
        let alive = matches!(gone.fate, Fate::Open | Fate::Left);
        Some(Parting { lingers: alive && !unread && (gone.first || !gone.finished), finished: gone.finished, told: (gone.peer, if unread { Arrived::Reset } else { Arrived::End }) })
    }

    /// 受け付けられないまま無くなった `id`: 読み残しが無くても、相手は切断される。
    pub fn abort(&mut self, id: u64) {
        let Some(gone) = self.0.remove(&id) else { return };
        if let Some(other) = self.0.get_mut(&gone.peer) {
            (other.finished, other.fate) = (true, Fate::Reset);
        }
    }

    /// まだ知らせていない失敗を、知らせたことにして返す (`SO_ERROR`)。
    ///
    /// # 契約
    /// - 後: 同じ失敗は二度返さない @test(sake-net-core inet::streams::tests::a_pending_failure_is_taken_once)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも
    pub fn fault(&mut self, id: u64) -> Option<Trouble> {
        let end = self.0.get_mut(&id)?;
        let fault = match end.fate {
            Fate::Reset => Trouble::ConnectionReset,
            Fate::Piped => Trouble::NoReader,
            Fate::Open | Fate::Left | Fate::Broken => return None,
        };
        end.fate = Fate::Broken;
        Some(fault)
    }

    /// 表に並ぶなら、接続の段階と読んでいない長さ (届いた終わりも 1 と数える)。閉じ切ったか切れたものは並ばない。
    ///
    /// # 契約
    /// - 後: 閉じ切れば `None` @test(sake-net-core inet::streams::tests::a_connection_is_listed_until_both_ends_finish)
    ///
    /// 篩型で絞らない: 番号はどの値でも
    #[must_use]
    pub fn listed(&self, id: u64) -> Option<(Phase, usize)> {
        let end = self.0.get(&id)?;
        if end.closed() {
            return None;
        }
        let phase = match (end.shut.write, end.finished) {
            (true, _) => Phase::FinWait2,
            (false, true) => Phase::CloseWait,
            (false, false) => Phase::Established,
        };
        Some((phase, end.inbox.len().saturating_add(usize::from(end.finished && !end.seen))))
    }

    /// 相手の送りが終わったか、切れていて、読むものが尽きれば待たずに終わるか。
    #[must_use]
    pub fn over(&self, id: u64) -> bool {
        self.0.get(&id).is_some_and(|end| end.over() || end.closed())
    }

    /// まだ知らせていない失敗があるか、切れているか。
    #[must_use]
    pub fn broken(&self, id: u64) -> bool {
        self.0.get(&id).is_some_and(|end| matches!(end.fate, Fate::Reset | Fate::Piped | Fate::Broken))
    }

    /// 相手の番号。
    #[must_use]
    pub fn peer(&self, id: u64) -> Option<u64> {
        self.0.get(&id).map(|end| end.peer)
    }

    /// 先に終えた `id` に相手の終わりも届いたか (`TIME_WAIT` に移る)。
    ///
    /// # 契約
    /// - 後: 先に終えた側だけ @test(sake-net-core inet::streams::tests::a_connection_is_listed_until_both_ends_finish)
    ///
    /// 篩型で絞らない: 番号はどの値でも
    #[must_use]
    pub fn waited_out(&self, id: u64) -> bool {
        self.0.get(&id).is_some_and(|end| end.first && end.shut.write && end.finished)
    }

    /// `getpeername` が答えられるか。
    #[must_use]
    pub fn named(&self, id: u64) -> bool {
        self.0.get(&id).is_some_and(|end| !end.closed())
    }

    /// 読んでいない長さ (`FIONREAD`)。
    #[must_use]
    pub fn waiting(&self, id: u64) -> usize {
        self.0.get(&id).map(|end| end.inbox.len()).absent(Absent::NotFound, 0)
    }

    /// もう進まない向き。受ける向きは相手が送りを終えるか自分で閉じれば、送る向きは自分で閉じれば、切れれば両方。
    ///
    /// # 契約
    /// - 後: つながっていなければ、どちらの向きも進む
    ///   @test(sake-net-core inet::streams::tests::a_closed_peer_takes_one_more_send)
    ///
    /// 篩型で絞らない: 番号はどの値でも
    #[must_use]
    pub fn halves(&self, id: u64) -> Shut {
        let broken = self.broken(id);
        self.0.get(&id).map(|end| Shut { read: end.over() || broken, write: end.shut.write || broken }).absent(Absent::NotFound, Shut::default())
    }

    /// 待たずにできること。
    ///
    /// # 契約
    /// - 後: 相手の列が一杯なら書けない @test(sake-net-core inet::streams::tests::a_full_queue_stops_the_sender)
    ///
    /// 篩型で絞らない: 番号はどの値でも
    pub fn ready(&self, id: u64) -> Answer<Ready> {
        let end = self.at(id)?;
        let full = end.fate == Fate::Open && self.at(end.peer)?.inbox.len() >= CAPACITY;
        let broken = matches!(end.fate, Fate::Reset | Fate::Piped | Fate::Broken);
        Ok(Ready {
            read: !end.inbox.is_empty() || end.over() || broken,
            write: !full || end.shut.write,
            ended: broken || (end.shut.write && end.over()),
            // (知らせ終えた失敗は、POLLERR にならない)
            unread: matches!(end.fate, Fate::Reset | Fate::Piped),
            banded: false,
            shut: end.over(),
        })
    }
}

#[cfg(test)]
mod tests;
