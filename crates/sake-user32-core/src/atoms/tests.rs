use proptest::prelude::*;

use super::*;

#[test]
fn numbers_are_fresh_until_they_run_out() {
    let mut atoms = Atoms::default();
    let taken: Vec<u16> = std::iter::from_fn(|| atoms.take()).collect();
    assert_eq!(taken.first(), Some(&FIRST_ATOM));
    assert_eq!(taken.len(), usize::from(u16::MAX.wrapping_sub(FIRST_ATOM)));
    assert!(taken.windows(2).all(|pair| pair.first().map(|first| first.checked_add(1)) == Some(pair.last().copied())));
    let spent = atoms.clone();
    assert_eq!(atoms.take(), None);
    assert_eq!(atoms, spent);
    assert_eq!(atoms.register(vec![b'A'], vec![b'a']), None);
}

proptest! {
    #[test]
    fn a_name_keeps_its_number(names in prop::collection::vec(prop::collection::vec(b'a'..=b'f', 1..3), 1..12)) {
        let mut atoms = Atoms::default();
        let mut seen = std::collections::BTreeMap::new();
        for name in &names {
            let key = name.to_ascii_uppercase();
            let known = atoms.message(&key);
            prop_assert_eq!(known, seen.get(&key).map(|&(atom, _)| atom));
            let atom = atoms.register(key.clone(), name.clone());
            let (first, _) = *seen.entry(key.clone()).or_insert((atom.unwrap_or(0), name.clone()));
            prop_assert_eq!(atom, Some(first));
        }
        for (atom, name) in seen.values() {
            prop_assert_eq!(atoms.name_of(u32::from(*atom)), Some(name.as_slice()));
        }
        prop_assert_eq!(atoms.name_of(0), None);
    }
}
