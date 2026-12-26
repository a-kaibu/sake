//! 動かせるブロックの表。

use sake_ordered::BTreeMap;
use sake_save::Save;

use super::moveable::Moveable;

/// Global と Local のメモリの覚え: 動かせるブロック (手から) と、その中身の持ち主 (中身の先頭から手へ)。持ち主の表は、ブロックの表の中身の
/// 逆引きで、[`Globals::put`] と [`Globals::remove`] が揃えて変える。
#[derive(Debug, Default, Save)]
pub struct Globals {
    #[save(1)]
    moveable: BTreeMap<u32, Moveable>,
    #[save(2)]
    owners: BTreeMap<u32, u32>,
}

impl Globals {
    /// 手 `handle` の動かせるブロック。
    ///
    /// # 契約
    /// - 後: 最後に [`Globals::put`] で置いたブロック。置いていないか除いていれば `None` @test(owners_mirror_the_blocks)
    ///
    /// 篩型で絞らない: 手はどの値でも (引くだけ)
    #[must_use]
    pub fn block(&self, handle: u32) -> Option<Moveable> {
        self.moveable.get(&handle).copied()
    }

    /// 中身の先頭 `data` を持つブロックの手。
    ///
    /// # 契約
    /// - 後: 今の中身の先頭が `data` のブロックの手 @test(owners_mirror_the_blocks)
    ///
    /// 篩型で絞らない: 番地はどの値でも (引くだけ)
    #[must_use]
    pub fn owner(&self, data: u32) -> Option<u32> {
        self.owners.get(&data).copied()
    }

    /// 手 `handle` のブロックを `block` にする。
    ///
    /// # 契約
    /// - 後: 前の中身は誰のものでもなく、`block` の中身の持ち主は `handle` @test(owners_mirror_the_blocks)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 手はどの値でも (置くだけ)
    pub fn put(&mut self, handle: u32, block: Moveable) {
        self.remove(handle);
        self.moveable.insert(handle, block);
        if let Some(data) = block.data {
            self.owners.insert(data, handle);
        }
    }

    /// 手 `handle` のブロックを除く。
    ///
    /// # 契約
    /// - 後: ブロックも、その中身の持ち主も無い @test(owners_mirror_the_blocks)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 手はどの値でも (除くだけ)
    pub fn remove(&mut self, handle: u32) {
        if let Some(Moveable { data: Some(data), .. }) = self.moveable.remove(&handle) {
            self.owners.remove(&data);
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sake_ordered::BTreeMap;

    use super::{Globals, Moveable};

    proptest! {
        /// 置き換えと除くことをどう並べても、持ち主の表は、生きているブロックの中身の逆引きのまま (中身は一度に一つのブロックのもの)。
        #[test]
        fn owners_mirror_the_blocks(steps in proptest::collection::vec((0u32..4, prop_oneof![Just(None), (0u32..6).prop_map(|data| Some(Some(data))), Just(Some(None))]), 0..40)) {
            let mut globals = Globals::default();
            let mut model: BTreeMap<u32, Option<u32>> = BTreeMap::default();
            for (handle, step) in steps {
                match step {
                    None => {
                        globals.remove(handle);
                        model.remove(&handle);
                    }
                    Some(data) => {
                        if data.is_some() && model.iter().any(|(other, held)| *other != handle && *held == data) {
                            continue;
                        }
                        globals.put(handle, Moveable { data, size: 1, locks: 0, discardable: false, shared: false });
                        model.insert(handle, data);
                    }
                }
                for handle in 0..4 {
                    prop_assert_eq!(globals.block(handle).map(|block| block.data), model.get(&handle).copied());
                }
                for data in 0..6 {
                    prop_assert_eq!(globals.owner(data), model.iter().find(|(_, held)| **held == Some(data)).map(|(handle, _)| *handle));
                }
            }
        }
    }
}
