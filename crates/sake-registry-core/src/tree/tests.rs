use proptest::prelude::*;

use super::*;

proptest! {
    /// 値は、書いた名前のどの大文字と小文字でも引けて、中身の替えと除きは並びを変えない。
    #[test]
    fn values_are_found_by_any_case(steps in prop::collection::vec(("[a-cA-C]{0,2}", prop::option::of(any::<u8>())), 0..20)) {
        let mut registry = Registry::default();
        let key = registry.add(KeyId(0), &units("Key"), Known::All);
        let node = registry.node_mut(key).unwrap();
        let mut model: Vec<(String, u8)> = Vec::new();
        for (name, content) in steps {
            let at = model.iter().position(|(held, _)| held.eq_ignore_ascii_case(&name));
            if let Some(byte) = content {
                node.values.store(units(&name), Data::Bytes(REG_DWORD, vec![byte]));
                match at {
                    Some(at) => model[at].1 = byte,
                    None => model.push((name, byte)),
                }
            } else {
                prop_assert_eq!(node.values.forget(&units(&name)), at.is_some());
                at.map(|at| model.remove(at));
            }
            let held: Vec<(Vec<u16>, Data)> = node.values.iter().map(|value| (value.name.clone(), value.data.clone())).collect();
            let expected: Vec<(Vec<u16>, Data)> = model.iter().map(|(name, byte)| (units(name), Data::Bytes(REG_DWORD, vec![*byte]))).collect();
            prop_assert_eq!(held, expected);
        }
    }
}
