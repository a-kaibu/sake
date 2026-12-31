use proptest::prelude::*;

use super::*;
use crate::keys::{Ansi, Wide};
use crate::testing::{Machine, NULL, OUT, SIZE};
use crate::tree::REG_SZ;

/// 名前を受け取る所。
const LISTED: Va = Va::new(0x900);
/// 時刻を受け取る所。
const TIME: Va = Va::new(0x60);

/// `LISTED` の W 版の名前。
fn listed(machine: &mut Machine) -> String {
    let units = machine.heap.guest().wide_string(LISTED, 32).unwrap().unwrap();
    units.iter().map(|unit| char::from(u8::try_from(*unit).unwrap())).collect()
}

proptest! {
    /// 番号の順は大文字にした名前の順で、入れ物が足りないときだけ ERROR_MORE_DATA。
    #[test]
    fn children_are_listed_in_upper_case_order(names in prop::collection::btree_map("[A-C]{1,3}", any::<bool>(), 0..6), room in 0u32..6) {
        let mut machine = Machine::new();
        let base = machine.base();
        let (key, _) = machine.create(base, "k", 0x8);
        machine.now = 77;
        for (name, lower) in names.iter().rev() {
            machine.create(key, &if *lower { name.to_ascii_lowercase() } else { name.clone() }, 0);
        }
        for (index, name) in (0..).zip(names.keys()) {
            machine.set(SIZE, 4);
            let done = reg_enum_key_ex::<Wide>(machine.keys(), (key, Index(index), LISTED, SIZE, NULL, NULL, NULL, TIME)).unwrap().value;
            prop_assert_eq!((done, machine.word(TIME)), (0, 77));
            prop_assert_eq!(listed(&mut machine).to_ascii_uppercase(), name.as_str());
            prop_assert_eq!(machine.word(SIZE), u32::try_from(name.len()).unwrap());
            let short = reg_enum_key::<Wide>(machine.keys(), (key, Index(index), LISTED, Capacity(room))).unwrap().value;
            prop_assert_eq!(short, if host_len(room) > name.len() { 0 } else { WinError::MORE_DATA.number() });
        }
        let past = Index(u32::try_from(names.len()).unwrap());
        prop_assert_eq!(reg_enum_key::<Ansi>(machine.keys(), (key, past, LISTED, Capacity(room))).unwrap().value, 259);
    }

    /// 値は作った順に並び、大きさだけも聞ける。
    #[test]
    fn values_are_listed_as_made(names in prop::collection::hash_set("[a-z]{1,3}", 0..6), text in "[a-z]{0,8}") {
        let mut machine = Machine::new();
        let base = machine.base();
        let (key, _) = machine.create(base, "k", 0x3);
        for name in &names {
            machine.store(key, name, (REG_SZ, &text));
        }
        let size = Va::new(0x68);
        for (index, name) in (0..).zip(&names) {
            machine.set(SIZE, 4);
            let done = reg_enum_value::<Wide>(machine.keys(), (key, Index(index), LISTED, SIZE, NULL, OUT, NULL, size)).unwrap().value;
            prop_assert_eq!((done, machine.word(OUT)), (0, REG_SZ));
            prop_assert_eq!(&listed(&mut machine), name);
            prop_assert_eq!(host_len(machine.word(size)), text.len().saturating_add(1).saturating_mul(2));
        }
    }
}
