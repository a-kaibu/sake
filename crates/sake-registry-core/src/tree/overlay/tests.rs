use std::collections::BTreeMap;

use proptest::prelude::*;

use super::*;
use crate::tree::{Data, REG_DWORD, units};

/// 名前と中身の列を順に書いた値。
fn stored(list: &[(String, u8)]) -> Values {
    let mut values = Values::default();
    for (name, byte) in list {
        values.store(units(name), Data::Bytes(REG_DWORD, vec![*byte]));
    }
    values
}

proptest! {
    /// 重ねた値は、下の側、上の側の順に大文字の名前で上書きした並んだ表と同じ。
    #[test]
    fn the_overlay_matches_a_sorted_map(over in prop::collection::vec(("[a-cA-C]{0,2}", any::<u8>()), 0..8), under in prop::collection::vec(("[a-cA-C]{0,2}", any::<u8>()), 0..8)) {
        let mut model = BTreeMap::new();
        for side in [&under, &over] {
            let mut own: Vec<(String, String, u8)> = Vec::new();
            for (name, byte) in side {
                match own.iter_mut().find(|(folded, ..)| *folded == name.to_ascii_uppercase()) {
                    Some(held) => held.2 = *byte,
                    None => own.push((name.to_ascii_uppercase(), name.clone(), *byte)),
                }
            }
            for (folded, name, byte) in own {
                model.insert(folded, (units(&name), Data::Bytes(REG_DWORD, vec![byte])));
            }
        }
        let merged = Values::overlaid(&stored(&over), &stored(&under));
        let held: Vec<(Vec<u16>, Data)> = merged.each().map(|value| (value.name.clone(), value.data.clone())).collect();
        prop_assert_eq!(held, model.into_values().collect::<Vec<_>>());
    }
}
