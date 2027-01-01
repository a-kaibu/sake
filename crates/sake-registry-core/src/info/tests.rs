use proptest::prelude::*;

use super::*;
use crate::keys::Wide;
use crate::testing::{DATA, Machine, NAME, NULL, SIZE};

/// 数を受け取る所の始め。
const COUNTS: Va = Va::new(0x900);

proptest! {
    /// 子の数と値の数と、それぞれの長さの最大。
    #[test]
    fn the_totals_count_every_child_and_value(children in prop::collection::btree_set("[a-z]{1,6}", 0..5), values in prop::collection::btree_map("[a-z]{1,6}", "[a-z]{0,9}", 0..5)) {
        let mut machine = Machine::new();
        let base = machine.base();
        let (key, _) = machine.create(base, "k", 0x3);
        for child in &children {
            machine.create(key, child, 0);
        }
        for (name, text) in &values {
            machine.store(key, name, (REG_SZ, text));
        }
        let at = |index: u32| Va::new(COUNTS.get().saturating_add(index.saturating_mul(4)));
        let args = (key, NULL, NULL, NULL, at(0), at(1), at(2), at(3), at(4), at(5), NULL, NULL);
        prop_assert_eq!(reg_query_info_key::<Wide>(machine.keys(), args).unwrap().value, 0);
        let longest = |lengths: &mut dyn Iterator<Item = usize>| u32::try_from(lengths.max().unwrap_or_default()).unwrap();
        let data = if values.is_empty() { 0 } else { longest(&mut values.values().map(String::len)).saturating_add(1).saturating_mul(2) };
        let counts: [u32; 6] = machine.heap.guest().words(COUNTS).unwrap();
        prop_assert_eq!(counts, [u32::try_from(children.len()).unwrap(), longest(&mut children.iter().map(String::len)), 0, u32::try_from(values.len()).unwrap(), longest(&mut values.keys().map(String::len)), data]);
    }

    /// 副キーの既定の値は、書いた文字列のまま読める。書く前は空の文字列。
    #[test]
    fn the_default_value_is_kept_under_a_name(name in "[a-c]{1,3}", text in "[ -~]{0,20}") {
        let mut machine = Machine::new();
        let base = machine.base();
        let (key, _) = machine.create(base, "k", 0x3);
        machine.create(key, &name, 0);
        machine.spell(Encoding::Ansi, NAME, &name);
        prop_assert_eq!(reg_query_value_a(machine.keys(), (key, NAME, NULL, SIZE)).unwrap().value, 0);
        prop_assert_eq!(machine.word(SIZE), 1);
        let size = machine.spell(Encoding::Ansi, DATA, &text);
        prop_assert_eq!(reg_set_value_a(machine.keys(), (key, NAME, ValueType(REG_SZ), DATA, Capacity(0))).unwrap().value, 0);
        machine.set(SIZE, size);
        prop_assert_eq!(reg_query_value_a(machine.keys(), (key, NAME, COUNTS, SIZE)).unwrap().value, 0);
        prop_assert_eq!(machine.word(SIZE), size);
        let read = machine.heap.guest().c_string(COUNTS, 64).unwrap();
        prop_assert_eq!(read, Some(text.into_bytes()));
    }
}
