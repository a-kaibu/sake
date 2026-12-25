//! 番地ごとの、待つスレッドの列 (SRW ロック・条件変数・WaitOnAddress の待ち)。起こす合図は呼び出し側が持つ。Windows 実機との照合は
//! sake の guest/srwlock.c・guest/waitaddr.c の縦断試験。

use std::collections::VecDeque;

use sake_ordered::BTreeMap;
use sake_save::Save;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 列の先頭からの起こし方 (guest/crt/kernelbase.c の PARK_*)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wake {
    /// 一つ。
    One,
    /// 全て。
    All,
    /// 錠: 先頭が排他なら一つ、共有なら続く共有の全て。
    Lock,
}

impl Wake {
    /// 番号 `how` の起こし方。
    ///
    /// # 契約
    /// - 拒む: 知らない番号は `None`
    /// - 後: 0 は一つ、1 は全て、2 は錠 @kani(park_wake_counts) @test(only_three_ways_are_named)
    ///
    /// 篩型で絞らない: 番号はどの値でも (比べるだけ)
    #[must_use]
    pub const fn named(how: u32) -> Option<Wake> {
        match how {
            0 => Some(Wake::One),
            1 => Some(Wake::All),
            2 => Some(Wake::Lock),
            _ => None,
        }
    }

    /// 起こすスレッドの数: `leading_shared` は先頭から続く共有のスレッドの数、`len` は列の長さ。
    ///
    /// # 契約
    /// - 後: 一つは 1、全ては `len`、錠は先頭が排他なら 1 で共有なら続く共有の全て。列の長さを越えない @kani(park_wake_counts) @test(calls_match_the_flat_list)
    ///
    /// 篩型で絞らない: 数はどの値でも (小さい方を選ぶだけ)
    const fn count(self, leading_shared: usize, len: usize) -> usize {
        let wanted = match self {
            Wake::One => 1,
            Wake::All => len,
            Wake::Lock if leading_shared == 0 => 1,
            Wake::Lock => leading_shared,
        };
        if wanted < len { wanted } else { len }
    }
}

/// 列に並ぶ一つのスレッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Parked<T> {
    /// 並んだスレッド。
    #[save(1)]
    thread: T,
    /// 錠を排他で取ろうとしているか (錠の他は偽)。
    #[save(2)]
    exclusive: bool,
}

/// 語の番地から、並んだ順のスレッドの列へ (空の列は置かない)。
#[derive(Debug, Save)]
#[save(transparent)]
pub struct Lines<T>(BTreeMap<u32, VecDeque<Parked<T>>>);

impl<T> Default for Lines<T> {
    fn default() -> Lines<T> {
        Lines(BTreeMap::new())
    }
}

impl<T: Copy + PartialEq> Lines<T> {
    /// `thread` を `address` の列の終わりに加える。
    ///
    /// # 契約
    /// - 後: 列の終わりに並ぶ @test(calls_match_the_flat_list)
    ///
    /// 篩型で絞らない: 番地はゲストが決める
    pub fn join(&mut self, address: u32, thread: T, exclusive: bool) {
        self.0.entry(address).or_default().push_back(Parked { thread, exclusive });
    }

    /// `address` に並んでいるスレッドがあるか。
    ///
    /// # 契約
    /// - 後: 列があれば真 @test(calls_match_the_flat_list)
    ///
    /// 篩型で絞らない: 番地はゲストが決める
    #[must_use]
    pub fn any_at(&self, address: u32) -> bool {
        self.0.contains_key(&address)
    }

    /// `address` の列の先頭から `wake` の数だけ、並んだ順に取り出す。
    ///
    /// # 契約
    /// - 後: [`Wake::count`] の数のスレッドを取り出し、列が空になれば消す。列が無ければ空 @test(calls_match_the_flat_list)
    ///
    /// 篩型で絞らない: 番地はゲストが決める
    #[must_use = "取り出したスレッドは起こす"]
    pub fn take(&mut self, address: u32, wake: Wake) -> Vec<T> {
        let Some(queue) = self.0.get_mut(&address) else { return Vec::new() };
        let shared = queue.iter().take_while(|parked| !parked.exclusive).count();
        let count = wake.count(shared, queue.len());
        let taken = queue.drain(..count).map(|parked| parked.thread).collect();
        if queue.is_empty() {
            self.0.remove(&address);
        }
        taken
    }

    /// `thread` を `address` の列から外す (時間切れ)。
    ///
    /// # 契約
    /// - 拒む: 列に並んでいなければ偽で何も変えない
    /// - 後: 列から外し、列が空になれば消して真 @test(calls_match_the_flat_list)
    ///
    /// 篩型で絞らない: 番地はゲストが決める
    #[must_use]
    pub fn leave(&mut self, address: u32, thread: T) -> bool {
        let Some(queue) = self.0.get_mut(&address) else { return false };
        let before = queue.len();
        queue.retain(|parked| parked.thread != thread);
        let left = queue.len() != before;
        if queue.is_empty() {
            self.0.remove(&address);
        }
        left
    }

    /// 終わった `thread` を全ての列から外す。
    ///
    /// # 契約
    /// - 後: `thread` はどの列にも並ばず、空になった列は消える @test(calls_match_the_flat_list)
    ///
    /// 篩型で絞らない: スレッドはどの値でも (比べて外すだけ)
    pub fn forget(&mut self, thread: T) {
        self.0.retain(|_, queue| {
            queue.retain(|parked| parked.thread != thread);
            !queue.is_empty()
        });
    }
}
