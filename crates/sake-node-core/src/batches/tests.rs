//! まとまりの数え方を、まとまりごとの集合を持つ素朴な模型と比べる。

use proptest::prelude::*;

use super::*;

#[derive(Clone, Debug)]
enum Deed {
    /// バイト数と module の数。
    Load(usize, usize),
    /// 読み込んだ何番目か (もう返したものと、知らない番号も)。
    Release(i32),
}

fn deeds() -> impl Strategy<Value = Vec<Deed>> {
    proptest::collection::vec(prop_oneof![(0usize..1000, 0usize..5).prop_map(|(bytes, count)| Deed::Load(bytes, count)), (-1i32..30).prop_map(Deed::Release)], 0..40)
}

proptest! {
    #[test]
    fn a_batch_is_held_until_its_last_module_is_returned(deeds in deeds()) {
        let mut batches = Batches::new();
        let mut model: Vec<(usize, Vec<i32>)> = Vec::new();
        let mut next = 0..;
        for deed in deeds {
            match deed {
                Deed::Load(bytes, count) => {
                    let modules: Vec<i32> = next.by_ref().take(count).collect();
                    batches.load(bytes, &modules);
                    model.push((bytes, modules));
                }
                Deed::Release(module) => {
                    batches.release(module);
                    for (_, modules) in &mut model {
                        modules.retain(|other| *other != module);
                    }
                }
            }
            model.retain(|(_, modules)| !modules.is_empty());
            prop_assert_eq!(batches.held(), model.iter().map(|(bytes, _)| bytes).sum::<usize>());
        }
        prop_assert_eq!(batches.take(), model.into_iter().flat_map(|(_, modules)| modules).collect::<Vec<_>>());
        prop_assert_eq!((batches.held(), batches.take()), (0, Vec::new()));
    }
}
