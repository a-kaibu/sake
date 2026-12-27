//! 頂点属性の場所 (glBindAttribLocation)。

use sake_ordered::BTreeMap;

use crate::state::MOST_ATTRIBUTES;

/// 頂点の入力 `names` の属性の場所。組み込みの入力は場所が無い。`bindings` で決めた名前はその場所で、他は使っていない一番小さい
/// 場所。`gl_Vertex` を使う段 (`positioned`) では 0 を飛ばす。場所が足りなければ無い。
///
/// # 契約
/// - 後: 決めた名前はその場所、他は決めた場所と重ならない別々の場所 @test(free_names_get_different_places)
pub(super) fn located(names: &[Vec<u8>], bindings: &BTreeMap<Vec<u8>, u32>, positioned: bool) -> Option<Vec<Option<u32>>> {
    let builtin = |name: &[u8]| name.starts_with(b"gl_");
    let mut taken: Vec<u32> = names.iter().filter(|name| !builtin(name)).filter_map(|name| bindings.get(name).copied()).collect();
    let mut free = u32::from(positioned);
    let mut made = Vec::new();
    for name in names {
        if builtin(name) {
            made.push(None);
            continue;
        }
        if let Some(bound) = bindings.get(name) {
            made.push(Some(*bound));
            continue;
        }
        while taken.contains(&free) {
            free = free.saturating_add(1);
        }
        if free >= MOST_ATTRIBUTES {
            return None;
        }
        taken.push(free);
        made.push(Some(free));
    }
    Some(made)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sake_ordered::BTreeMap;

    use super::located;

    proptest! {
        /// 決めた名前はその場所で、他は決めた場所を避けた別々の場所。
        #[test]
        fn free_names_get_different_places(count in 0_usize..20, bound in proptest::collection::vec((0_usize..20, 0_u32..16), 0..4), positioned in any::<bool>()) {
            let names: Vec<Vec<u8>> = core::iter::once(b"gl_Vertex".to_vec()).chain((0..count).map(|at| format!("a{at}").into_bytes())).collect();
            let bindings: BTreeMap<Vec<u8>, u32> = bound.into_iter().map(|(at, place)| (format!("a{at}").into_bytes(), place)).collect();
            if let Some(made) = located(&names, &bindings, positioned) {
                prop_assert_eq!(made.len(), names.len());
                prop_assert_eq!(made.first(), Some(&None));
                let mut unbound = Vec::new();
                for (name, place) in names.iter().zip(&made).skip(1) {
                    let place = place.unwrap();
                    prop_assert!(place < 16);
                    if let Some(&held) = bindings.get(name) {
                        prop_assert_eq!(place, held);
                    } else {
                        prop_assert!(!unbound.contains(&place) && !names.iter().any(|other| bindings.get(other) == Some(&place)));
                        prop_assert!(!positioned || place > 0);
                        unbound.push(place);
                    }
                }
            }
        }
    }
}
