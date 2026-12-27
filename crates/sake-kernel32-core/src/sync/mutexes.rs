//! プロセスの mutex の表。名前とハンドルの数は [`Objects`](crate::sync::Objects) が持つ。合図を変えるのは kome を持つ側で、ここは
//! どの合図を 1 にするかを答える。

use kome::ObjectId;
use sake_ordered::BTreeMap;
use sake_save::Save;

use crate::sync::MutexKey;
use crate::wait::mutex::Mutex;

#[cfg(test)]
mod tests;

/// 鍵から引く mutex。
#[derive(Debug, Default, Save)]
pub struct Mutexes {
    /// 鍵から引く mutex。
    #[save(1)]
    table: BTreeMap<MutexKey, Mutex<ObjectId>>,
    #[save(2)]
    next: u32,
    /// プロセスと共に終わったスレッドが捨て、まだ合図を 1 にしていないもの。
    #[save(3)]
    orphans: Vec<MutexKey>,
}

impl Mutexes {
    /// 新しい mutex を置く。
    ///
    /// # 契約
    /// - 拒む: 鍵が尽きれば何も置かず `None`
    /// - 後: 前に渡したどの鍵とも違う鍵で `mutex` を引ける @test(added_mutexes_get_new_keys)
    pub fn add(&mut self, mutex: Mutex<ObjectId>) -> Option<MutexKey> {
        let key = MutexKey::new(self.next);
        self.next = self.next.checked_add(1)?;
        self.table.insert(key, mutex);
        Some(key)
    }

    /// `key` の mutex。
    ///
    /// # 契約
    /// - 後: 表にあればその mutex、無ければ `None` @test(added_mutexes_get_new_keys)
    #[must_use]
    pub fn get(&self, key: MutexKey) -> Option<&Mutex<ObjectId>> {
        self.table.get(&key)
    }

    /// `key` の mutex を変える。
    ///
    /// # 契約
    /// - 後: 表にあればその mutex、無ければ `None` @test(added_mutexes_get_new_keys)
    pub fn get_mut(&mut self, key: MutexKey) -> Option<&mut Mutex<ObjectId>> {
        self.table.get_mut(&key)
    }

    /// `key` の mutex を消す。
    ///
    /// # 契約
    /// - 後: `key` の mutex は無い @test(added_mutexes_get_new_keys)
    pub fn remove(&mut self, key: MutexKey) {
        self.table.remove(&key);
    }

    /// 待ったまま終わったスレッドを、`key` の mutex を待つスレッドの数から除く (mutex が消えていれば何もしない)。
    ///
    /// # 契約
    /// - 拒む: 待つスレッドの数が 0 なら失敗の理由
    /// - 後: `key` の mutex を待つスレッドの数が一つ減る @test(a_waiter_that_left_is_not_counted)
    pub fn left_waiting(&mut self, key: MutexKey) -> Result<(), &'static str> {
        if let Some(mutex) = self.table.get_mut(&key) {
            mutex.leave_wait().ok_or("mutex を待つスレッドの数")?;
        }
        Ok(())
    }

    /// 終わったスレッド `id` が持っていた mutex を捨て、すぐに 1 にする合図を返す。プロセスごと終わった (`alive` が偽) なら何も返さず、
    /// [`Mutexes::take_orphans`] が返すまで覚える。
    ///
    /// # 契約
    /// - 後: `id` の持っていた mutex は持ち主が無くなり捨てられた印が立つ。`alive` ならその合図を返し、でなければ覚える @test(an_ended_thread_abandons_what_it_held)
    pub fn abandon(&mut self, id: u32, alive: bool) -> Vec<ObjectId> {
        let mut signals = Vec::new();
        for (key, mutex) in &mut self.table {
            if !mutex.abandon(id) {
                continue;
            }
            if alive {
                signals.push(mutex.signal());
            } else {
                self.orphans.push(*key);
            }
        }
        signals
    }

    /// 終わったプロセスのスレッドが捨てた、残っている mutex の鍵と合図を一度だけ返す。
    ///
    /// # 契約
    /// - 後: 覚えていたもののうち表に残るものを返し、覚えは空になる @test(an_ended_thread_abandons_what_it_held)
    pub fn take_orphans(&mut self) -> Vec<(MutexKey, ObjectId)> {
        let mut found = Vec::new();
        for key in core::mem::take(&mut self.orphans) {
            if let Some(mutex) = self.table.get(&key) {
                found.push((key, mutex.signal()));
            }
        }
        found
    }
}
