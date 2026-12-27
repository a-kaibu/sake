//! ウィンドウに差し替えの手続き (comctl32 の `SetWindowSubclass`) を重ねる順番。新しく足したものから先に呼び、同じ手続きと番号を
//! もう一度足すと値だけが替わる。

use sake_save::Save;

/// 重ねた手続き一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Link {
    /// 手続き。
    #[save(1)]
    pub proc: u32,
    /// 呼び分けの番号。
    #[save(2)]
    pub id: u64,
    /// 手続きへ渡す値。
    #[save(3)]
    pub data: u64,
    /// 足した順の番号 (1 から)。
    #[save(4)]
    pub serial: u32,
}

/// 手続きと番号の組。同じ組は一つだけ重ねる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    /// 手続き。
    pub proc: u32,
    /// 呼び分けの番号。
    pub id: u64,
}

/// 一つのウィンドウに重ねた手続き (新しい順)。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Chain {
    #[save(1)]
    links: Vec<Link>,
    #[save(2)]
    made: u32,
}

impl Chain {
    /// `key` の手続きを足すか、あれば値を `data` にする。
    pub fn set(&mut self, key: Key, data: u64) {
        if let Some(link) = self.links.iter_mut().find(|link| link.is(key)) {
            link.data = data;
        } else {
            self.made = self.made.saturating_add(1);
            self.links.insert(0, Link { proc: key.proc, id: key.id, data, serial: self.made });
        }
    }

    /// `key` の手続きの値。
    #[must_use]
    pub fn data(&self, key: Key) -> Option<u64> {
        self.links.iter().find(|link| link.is(key)).map(|link| link.data)
    }

    /// `key` の手続きを外す。重ねてあれば真。
    pub fn remove(&mut self, key: Key) -> bool {
        let before = self.links.len();
        self.links.retain(|link| !link.is(key));
        self.links.len() != before
    }

    /// 呼んでいる手続きの番号が `serial` のとき次に呼ぶ手続き。`None` はまだ一つも呼んでいない。
    #[must_use]
    pub fn older(&self, serial: Option<u32>) -> Option<Link> {
        self.links.iter().copied().find(|link| serial.is_none_or(|serial| link.serial < serial))
    }

    /// 一つも重ねていないか。
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.links.is_empty()
    }
}

impl Link {
    const fn is(self, key: Key) -> bool {
        self.proc == key.proc && self.id == key.id
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Chain, Key};

    #[derive(Clone, Copy, Debug)]
    enum Step {
        Set(Key, u64),
        Remove(Key),
    }

    fn key() -> impl Strategy<Value = Key> {
        (0..3_u32, 0..3_u64).prop_map(|(proc, id)| Key { proc, id })
    }

    fn step() -> impl Strategy<Value = Step> {
        prop_oneof![(key(), any::<u64>()).prop_map(|(key, data)| Step::Set(key, data)), key().prop_map(Step::Remove)]
    }

    proptest! {
        /// 順に呼ぶと、外していない組を一度ずつ、足した順の逆に通る。
        #[test]
        fn calls_every_link_once_newest_first(steps in prop::collection::vec(step(), 0..40)) {
            let mut chain = Chain::default();
            let mut model: Vec<(Key, u64)> = Vec::new();
            for step in steps {
                match step {
                    Step::Set(key, data) => {
                        chain.set(key, data);
                        match model.iter_mut().find(|(known, _)| *known == key) {
                            Some(found) => found.1 = data,
                            None => model.insert(0, (key, data)),
                        }
                    }
                    Step::Remove(key) => {
                        let known = model.iter().any(|(other, _)| *other == key);
                        prop_assert_eq!(chain.remove(key), known);
                        model.retain(|(other, _)| *other != key);
                    }
                }
            }
            prop_assert_eq!(chain.is_empty(), model.is_empty());
            let mut walked = Vec::new();
            let mut at = None;
            while let Some(link) = chain.older(at) {
                let key = Key { proc: link.proc, id: link.id };
                prop_assert_eq!(chain.data(key), Some(link.data));
                walked.push((key, link.data));
                at = Some(link.serial);
            }
            prop_assert_eq!(walked, model);
        }
    }
}
