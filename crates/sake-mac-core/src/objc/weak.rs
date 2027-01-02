//! 弱い参照: ゲストの変数の番地と、指すオブジェクト。オブジェクトを返すとき、指していた変数を 0 にする。

use sake_ordered::BTreeMap;

/// 弱い変数一つの書き込み。
#[derive(Clone, Copy, Debug)]
pub struct Reference {
    /// 変数の番地。
    pub place: u64,
    /// 指すオブジェクト。0 は何も指さない。
    pub object: u64,
}

/// 一つのプロセスの弱い参照。
#[derive(Clone, Debug, Default)]
pub struct Weak {
    /// 変数の番地から、指すオブジェクト。
    places: BTreeMap<u64, u64>,
}

impl Weak {
    /// 変数が指すものを書き換える。
    ///
    /// # 契約
    /// - 後: `place` の指すものは `object` だけ @test(sake-mac-core objc::weak::tests::clearing_matches_the_model)
    pub fn store(&mut self, Reference { place, object }: Reference) {
        if object == 0 {
            self.places.remove(&place);
        } else {
            self.places.insert(place, object);
        }
    }

    /// `object` を返す: 指していた変数の番地を返して忘れる。
    ///
    /// # 契約
    /// - 後: `object` を指していた番地だけ @test(sake-mac-core objc::weak::tests::clearing_matches_the_model)
    pub fn cleared(&mut self, object: u64) -> Vec<u64> {
        let mut places = Vec::new();
        for (place, held) in &self.places {
            if *held == object {
                places.push(*place);
            }
        }
        for place in &places {
            self.places.remove(place);
        }
        places
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Reference, Weak};

    proptest! {
        #[test]
        fn clearing_matches_the_model(stores in proptest::collection::vec((0_u64..5, 0_u64..4), 0..30), object in 1_u64..4) {
            let mut weak = Weak::default();
            for &(place, object) in &stores {
                weak.store(Reference { place, object });
            }
            // (モデル: 番地ごとの最後の書き込み)
            let expected: Vec<u64> = (0..5).filter(|place| stores.iter().rev().find(|(at, _)| at == place).is_some_and(|(_, held)| *held == object)).collect();
            prop_assert_eq!(weak.cleared(object), expected);
            prop_assert_eq!(weak.cleared(object), Vec::<u64>::new());
        }
    }
}
