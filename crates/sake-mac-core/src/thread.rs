//! スレッドごとの値の鍵 (`pthread_key_create`)。

/// 一つめの鍵。0 は鍵にならない。
const FIRST: u64 = 1;
/// 作れる鍵の数 (macOS の答え、kikizake の組 dynamic)。
pub const KEYS: usize = 510;

/// `pthread_key_t`。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Key(pub u64);

/// 作った鍵と、鍵ごとの値。
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Keys {
    values: Vec<u64>,
}

impl Keys {
    /// 次の鍵。作り切っていれば `None`。
    ///
    /// # 契約
    /// - 後: 前に作った鍵と重ならず、値は 0 @test(a_key_keeps_its_own_value)
    pub fn create(&mut self) -> Option<Key> {
        if self.values.len() >= KEYS {
            return None;
        }
        let key = FIRST.saturating_add(u64::try_from(self.values.len()).ok()?);
        self.values.push(0);
        Some(Key(key))
    }

    /// 作った鍵の値の場所。
    fn value(&mut self, key: Key) -> Option<&mut u64> {
        let at = usize::try_from(key.0.checked_sub(FIRST)?).ok()?;
        self.values.get_mut(at)
    }

    /// `key` に `value` を置く。作っていない鍵なら何もせず `false`。
    ///
    /// # 契約
    /// - 後: 他の鍵の値は変わらない @test(a_key_keeps_its_own_value)
    pub fn set(&mut self, key: Key, value: u64) -> bool {
        match self.value(key) {
            Some(held) => {
                *held = value;
                true
            }
            None => false,
        }
    }

    /// `key` の値。作っていない鍵は `None`。
    ///
    /// # 契約
    /// - 後: 最後に置いた値 @test(a_key_keeps_its_own_value)
    pub fn get(&mut self, key: Key) -> Option<u64> {
        self.value(key).map(|held| *held)
    }
}

#[cfg(test)]
mod tests;
