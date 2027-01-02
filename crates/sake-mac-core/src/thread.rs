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

/// 作った鍵の、後始末の関数の番地 (0 は無し)。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Keys {
    destructors: Vec<u64>,
}

/// 一つのスレッドの、鍵ごとの値と、後始末の進み。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Specific {
    values: Vec<u64>,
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
    /// 後始末の関数 `destructor` を持つ次の鍵。作り切っていれば `None`。
    ///
    /// # 契約
    /// - 後: 前に作った鍵と重ならず、値は 0 @test(a_key_keeps_its_own_value)
    pub fn create(&mut self, destructor: u64) -> Option<Key> {
        if self.destructors.len() >= KEYS {
            return None;
        }
        let key = FIRST.saturating_add(u64::try_from(self.destructors.len()).ok()?);
        self.destructors.push(destructor);
        Some(Key(key))
    }

    /// 作った鍵の場所。
    fn place(&self, key: Key) -> Option<usize> {
        let at = usize::try_from(key.0.checked_sub(FIRST)?).ok()?;
        (at < self.destructors.len()).then_some(at)
    }
}

impl Specific {
    /// `key` に `value` を置く。作っていない鍵なら何もせず `false`。
    ///
    /// # 契約
    /// - 後: 他の鍵の値は変わらない @test(a_key_keeps_its_own_value)
    pub fn set(&mut self, keys: &Keys, key: Key, value: u64) -> bool {
        let Some(at) = keys.place(key) else { return false };
        if self.values.len() <= at {
            self.values.resize(at.saturating_add(1), 0);
        }
        if let Some(held) = self.values.get_mut(at) {
            *held = value;
        }
        true
    }

    /// `key` の値。作っていない鍵は `None`。
    ///
    /// # 契約
    /// - 後: 最後に置いた値 @test(a_key_keeps_its_own_value)
    #[must_use]
    pub fn get(&self, keys: &Keys, key: Key) -> Option<u64> {
        let at = keys.place(key)?;
        Some(self.values.get(at).copied().absent(Absent::NotFound, 0))
    }

    /// スレッドが終わるときに次に呼ぶ後始末の関数。鍵の順に、値を 0 にしてから呼ぶ。呼んだ回の後に値が残っていれば、
    /// 決まった回数まで繰り返す。
    ///
    /// # 契約
    /// - 後: 呼ぶ関数は有限回で尽きる @test(destructors_end_after_so_many_rounds)
    pub fn next_destructor(&mut self, keys: &Keys) -> Option<Destructor> {
        loop {
            if self.next >= keys.destructors.len() {
                if !self.called || self.round.saturating_add(1) >= ROUNDS {
                    return None;
                }
                self.round = self.round.saturating_add(1);
                self.next = 0;
                self.called = false;
            }
            let place = self.next;
            self.next = place.saturating_add(1);
            let at = keys.destructors.get(place).copied()?;
            match self.values.get_mut(place) {
                Some(value) if *value != 0 && at != 0 => {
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
