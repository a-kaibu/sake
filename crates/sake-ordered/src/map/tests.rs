//! 区切りの形の試験: 答えの試験 (`tests/model.rs`) からは見えない、行の詰まり方と上限。

use alloc::vec::Vec;

use proptest::prelude::*;

use super::BTreeMap;
use crate::capacity;

/// 区切りの約束: 空の区切りは表が空のときの `head` だけ、上限を超えず、鍵は狭義に増える。
fn check<V>(map: &BTreeMap<u16, V>) {
    let most = capacity::<(u16, V)>();
    assert!(!map.head.is_empty() || map.more.is_empty());
    assert!(map.more.iter().all(|rows| !rows.is_empty()));
    assert!(map.head.len() <= most && map.more.iter().all(|rows| rows.len() <= most));
    let keys: Vec<u16> = map.keys().copied().collect();
    assert!(keys.windows(2).all(|pair| pair[0] < pair[1]));
}

proptest! {
    #[test]
    fn a_chunk_never_holds_more_than_its_capacity(steps in prop::collection::vec((0..40_u8, 0..200_u16), 0..600)) {
        // 一行が大きいので区切りは 8 行で溢れ、割る・空になる・`head` を詰める道を何度も通る。
        let mut map = BTreeMap::new();
        for (step, key) in steps {
            match step {
                0 => {
                    let rest = map.split_off(&key);
                    check(&map);
                    check(&rest);
                    map = rest;
                }
                1..10 => { map.remove(&key); }
                10..20 => { map.entry(key).or_insert([1_u8; 200]); }
                _ => { map.insert(key, [0_u8; 200]); }
            }
            check(&map);
        }
        map.retain(|key, _| key % 7 == 0);
        check(&map);
    }
}

#[test]
fn growing_keys_fill_every_chunk() {
    let mut map = BTreeMap::new();
    for key in 0..1000_u16 {
        map.insert(key, [0_u8; 200]);
    }
    check(&map);
    assert_eq!(map.more.len(), 1000 / capacity::<(u16, [u8; 200])>() - 1);
}

#[test]
fn a_chunk_holds_about_a_kilobyte() {
    assert_eq!([capacity::<()>(), capacity::<u8>(), capacity::<u64>(), capacity::<[u8; 128]>(), capacity::<[u8; 5000]>()], [8, 1024, 128, 8, 8]);
}
