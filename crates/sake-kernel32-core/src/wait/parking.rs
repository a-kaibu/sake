//! 番地ごとの列と、並んだスレッドを起こす合図。合図を作って送るのは呼び出し側。Windows 実機との照合は sake の guest/srwlock.c の縦断試験。

use sake_ordered::BTreeMap;
use sake_save::Save;

use super::line::Lines;

#[cfg(test)]
mod tests;

/// 番地ごとの列と、スレッド `T` ごとの起こす合図 `S`。
#[derive(Debug, Save)]
pub struct Parking<T: Ord, S> {
    /// 語の番地ごとの列。
    #[save(1)]
    pub lines: Lines<T>,
    /// 一度でも並んだスレッドの起こす合図 (スレッドは一度に一つの列にだけ並ぶ)。
    #[save(2)]
    signals: BTreeMap<T, S>,
}

impl<T: Ord, S> Default for Parking<T, S> {
    fn default() -> Self {
        Parking { lines: Lines::default(), signals: BTreeMap::default() }
    }
}

impl<T: Copy + Ord, S: Copy> Parking<T, S> {
    /// 一度でも並んだスレッド `thread` の起こす合図。
    ///
    /// # 契約
    /// - 拒む: 覚えていなければ `None`
    /// - 後: [`Parking::remember`] で覚えた合図 @test(a_forgotten_thread_is_nowhere)
    pub fn signal(&self, thread: T) -> Option<S> {
        self.signals.get(&thread).copied()
    }

    /// スレッド `thread` を起こす合図 `signal` を覚える。
    pub fn remember(&mut self, thread: T, signal: S) {
        self.signals.insert(thread, signal);
    }

    /// 終わったスレッドを全ての列から外し、その起こす合図を渡す。
    ///
    /// # 契約
    /// - 拒む: 合図を覚えていなければ `None`
    /// - 後: `thread` はどの列にも並ばず、合図を覚えていれば表から消して返す @test(a_forgotten_thread_is_nowhere)
    pub fn forget(&mut self, thread: T) -> Option<S> {
        self.lines.forget(thread);
        self.signals.remove(&thread)
    }
}
