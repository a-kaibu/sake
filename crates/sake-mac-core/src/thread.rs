//! スレッドごとの値の鍵 (`pthread_key_create`) と、スレッドが終わるときの後始末。

use sake_num::{Absent, OrAbsent as _};

/// 一つめの鍵。0 は鍵にならない。
const FIRST: u64 = 1;
/// 作れる鍵の数 (macOS の答え、kikizake の組 dynamic)。
pub const KEYS: usize = 510;
/// 後始末の関数が値を置き直すとき、繰り返す回数 (`PTHREAD_DESTRUCTOR_ITERATIONS`)。
const ROUNDS: u32 = 4;

/// `pthread_key_t`。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Key(pub u64);

/// 鍵の番号の一つ分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Slot {
    /// この番号の鍵を消した回数。消す前に置いた値と区別する。
    generation: u64,
    /// 作ってある鍵の、後始末の関数の番地 (0 は無し)。消した番号は `None`。
    destructor: Option<u64>,
}

/// 作った鍵。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Keys {
    slots: Vec<Slot>,
}

/// 一つのスレッドの、鍵ごとの値と、後始末の進み。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Specific {
    /// 番号ごとの、置いたときの鍵の世代と値。
    values: Vec<(u64, u64)>,
    next: usize,
    round: u32,
    called: bool,
}

/// 呼ぶ後始末の関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Destructor {
    /// 関数の番地。
    pub at: u64,
    /// 渡す値。
    pub value: u64,
}

impl Keys {
    /// 後始末の関数 `destructor` を持つ鍵。番号は空いている一番小さいもの。作り切っていれば `None`。
    ///
    /// # 契約
    /// - 後: 作ってある鍵と重ならず、値は 0 @test(a_key_keeps_its_own_value)
    pub fn create(&mut self, destructor: u64) -> Option<Key> {
        let free = self.slots.iter().position(|slot| slot.destructor.is_none());
        let at = match free {
            Some(at) => at,
            None if self.slots.len() < KEYS => {
                self.slots.push(Slot { generation: 0, destructor: None });
                self.slots.len().saturating_sub(1)
            }
            None => return None,
        };
        self.slots.get_mut(at)?.destructor = Some(destructor);
        Some(Key(FIRST.saturating_add(u64::try_from(at).ok()?)))
    }

    /// `pthread_key_delete(key)`。作ってある鍵でなければ `false`。
    ///
    /// # 契約
    /// - 後: 消した鍵は使えず、同じ番号で作り直した鍵の値は 0 @test(a_deleted_key_forgets_its_values)
    pub fn delete(&mut self, key: Key) -> bool {
        let Some((at, _)) = self.held(key) else { return false };
        let Some(slot) = self.slots.get_mut(at) else { return false };
        *slot = Slot { generation: slot.generation.saturating_add(1), destructor: None };
        true
    }

    /// 作ってある鍵の場所と中身。
    fn held(&self, key: Key) -> Option<(usize, Slot)> {
        let at = usize::try_from(key.0.checked_sub(FIRST)?).ok()?;
        let slot = self.slots.get(at).copied()?;
        slot.destructor.is_some().then_some((at, slot))
    }
}

impl Specific {
    /// `key` に `value` を置く。作っていない鍵なら何もせず `false`。
    ///
    /// # 契約
    /// - 後: 他の鍵の値は変わらない @test(a_key_keeps_its_own_value)
    pub fn set(&mut self, keys: &Keys, key: Key, value: u64) -> bool {
        let Some((at, slot)) = keys.held(key) else { return false };
        if self.values.len() <= at {
            self.values.resize(at.saturating_add(1), (0, 0));
        }
        if let Some(held) = self.values.get_mut(at) {
            *held = (slot.generation, value);
        }
        true
    }

    /// `key` の値。作っていない鍵は `None`。
    ///
    /// # 契約
    /// - 後: 最後に置いた値 @test(a_key_keeps_its_own_value)
    #[must_use]
    pub fn get(&self, keys: &Keys, key: Key) -> Option<u64> {
        let (at, slot) = keys.held(key)?;
        let value = self.values.get(at).copied().filter(|(generation, _)| *generation == slot.generation).map(|(_, value)| value);
        Some(value.absent(Absent::NotFound, 0))
    }

    /// スレッドが終わるときに次に呼ぶ後始末の関数。鍵の順に、値を 0 にしてから呼ぶ。呼んだ回の後に値が残っていれば、
    /// 決まった回数まで繰り返す。
    ///
    /// # 契約
    /// - 後: 呼ぶ関数は有限回で尽きる @test(destructors_end_after_so_many_rounds)
    pub fn next_destructor(&mut self, keys: &Keys) -> Option<Destructor> {
        loop {
            if self.next >= keys.slots.len() {
                if !self.called || self.round.saturating_add(1) >= ROUNDS {
                    return None;
                }
                self.round = self.round.saturating_add(1);
                self.next = 0;
                self.called = false;
            }
            let place = self.next;
            self.next = place.saturating_add(1);
            let slot = keys.slots.get(place).copied()?;
            let Some(at) = slot.destructor else { continue };
            match self.values.get_mut(place) {
                Some((generation, value)) if *generation == slot.generation && *value != 0 && at != 0 => {
                    let value = std::mem::take(value);
                    self.called = true;
                    return Some(Destructor { at, value });
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests;
