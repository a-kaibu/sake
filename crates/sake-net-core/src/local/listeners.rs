//! 待ち受け (`listen`) の列。名前の引き方と、受け付ける端の作り方は呼ぶ側が持つ。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use std::collections::VecDeque;

use super::{Answer, Trouble};

/// 待てる数の上限 (`somaxconn`)。
const MOST_PENDING: u32 = 4096;

/// 待ち受け一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Listener {
    backlog: u32,
    pending: VecDeque<u64>,
}

/// 列に入れる接続。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arrival {
    /// 待ち受けるソケット。
    pub server: u64,
    /// 受け付けを待つ端。
    pub end: u64,
}

/// 待ち受けの全て。鍵はソケットの番号。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listeners(BTreeMap<u64, Listener>);

impl Listeners {
    /// 待ち受けが一つも無い状態。
    #[must_use]
    pub const fn new() -> Listeners {
        Listeners(BTreeMap::new())
    }

    /// 待ち受けているか。
    #[must_use]
    pub fn listening(&self, id: u64) -> bool {
        self.0.contains_key(&id)
    }

    /// 待ち受けを始めるか、待てる数を変える。
    ///
    /// # 契約
    /// - 後: 待てる数は `backlog` (4096 まで)。待っている接続は残る @test(sake-net-core local::listeners::tests::a_queue_takes_one_more_than_its_backlog)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 引数はどの値でも
    pub fn listen(&mut self, id: u64, backlog: u32) {
        let backlog = backlog.min(MOST_PENDING);
        if let Some(listener) = self.0.get_mut(&id) {
            listener.backlog = backlog;
        } else {
            self.0.insert(id, Listener { backlog, pending: VecDeque::new() });
        }
    }

    fn at(&self, server: u64) -> Answer<&Listener> {
        self.0.get(&server).ok_or(Trouble::Broken("待ち受けが無い"))
    }

    fn at_mut(&mut self, server: u64) -> Answer<&mut Listener> {
        self.0.get_mut(&server).ok_or(Trouble::Broken("待ち受けが無い"))
    }

    /// 列が一杯か。待てる数より一つ多く入る。
    ///
    /// # 契約
    /// - 拒む: 待ち受けていなければ `Trouble::Broken`
    /// - 後: 待っている数が待てる数を超えていれば真 @test(sake-net-core local::listeners::tests::a_queue_takes_one_more_than_its_backlog)
    ///
    /// 篩型で絞らない: 番号はどの値でも
    pub fn full(&self, server: u64) -> Answer<bool> {
        let listener = self.at(server)?;
        let pending = u64::try_from(listener.pending.len()).map_err(|_| Trouble::Broken("列の長さ"))?;
        Ok(pending > u64::from(listener.backlog))
    }

    /// 列の後ろに入れる。
    ///
    /// # 契約
    /// - 拒む: 待ち受けていなければ `Trouble::Broken`
    /// - 後: 入れた順に取り出せる @test(sake-net-core local::listeners::tests::connections_are_taken_in_order)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はどの値でも
    pub fn push(&mut self, arrival: Arrival) -> Answer<()> {
        self.at_mut(arrival.server)?.pending.push_back(arrival.end);
        Ok(())
    }

    /// 列の先頭を取り出す。
    ///
    /// # 契約
    /// - 拒む: 待ち受けていなければ `Trouble::Broken`
    /// - 後: 無ければ `None` @test(sake-net-core local::listeners::tests::connections_are_taken_in_order)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はどの値でも
    pub fn pop(&mut self, server: u64) -> Answer<Option<u64>> {
        Ok(self.at_mut(server)?.pending.pop_front())
    }

    /// 受け付けを待つ接続があるか。
    #[must_use]
    pub fn has_pending(&self, id: u64) -> bool {
        self.0.get(&id).is_some_and(|listener| !listener.pending.is_empty())
    }

    /// `end` がどこかの列で受け付けを待っているか。
    #[must_use]
    pub fn waiting(&self, end: u64) -> bool {
        self.0.values().any(|listener| listener.pending.contains(&end))
    }

    /// 受け付けを待っている数。
    #[must_use]
    pub fn queued(&self, id: u64) -> usize {
        self.0.get(&id).map(|listener| listener.pending.len()).absent(Absent::NotFound, 0)
    }

    /// 待ち受けをやめて、受け付けを待っていた端を返す。
    pub fn close(&mut self, id: u64) -> VecDeque<u64> {
        self.0.remove(&id).map(|listener| listener.pending).absent(Absent::NotFound, VecDeque::new())
    }
}

#[cfg(test)]
mod tests;
