//! 知らせの登録の性質。

use super::{Target, Watch, Watches};
use proptest::collection::vec;
use proptest::prelude::{ProptestConfig, any, prop_assert_eq, proptest};
use std::collections::BTreeMap;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 登録の番号は、その種類で使っていない一番小さい数で、同じ届け先は同じ種類に二度登録できない。二つの種類は混ざらない。
    #[test]
    fn cookies_are_the_smallest_free(steps in vec((any::<bool>(), any::<bool>(), any::<bool>(), 1u32..6), 0..64)) {
        let mut watches = Watches::default();
        let mut models = [BTreeMap::new(), BTreeMap::new()];
        for (occlusion, add, window, value) in steps {
            let (watch, model) = if occlusion { (Watch::Occlusion, &mut models[1]) } else { (Watch::Stereo, &mut models[0]) };
            if add {
                let target = if window { Target::Window(value) } else { Target::Event(value) };
                let free = (1..=u32::MAX).find(|cookie| !model.contains_key(cookie)).filter(|_| model.values().all(|held| *held != target));
                prop_assert_eq!(watches.add(watch, target), free);
                model.extend(free.map(|cookie| (cookie, target)));
            } else {
                watches.remove(watch, value);
                model.remove(&value);
            }
            prop_assert_eq!([&watches.stereo, &watches.occlusion], [&models[0], &models[1]]);
        }
    }
}
