use crate::keys::Need;
use proptest::prelude::*;

use super::*;
use crate::keys::{Ansi, Wide};
use crate::testing::{DATA, Machine, NAME, NULL, OUT, SIZE, UNTOUCHED};

/// 読んだ中身を置く所。
const READ: Va = Va::new(0x900);

proptest! {
    /// 書いた文字列はどちらの版でも読め、足りない入れ物は大きさだけを答える。除いた後は無い。
    #[test]
    fn what_is_set_is_queried(name in "[a-c]{0,3}", text in "[ -~]{0,20}", kind in prop_oneof![Just(REG_SZ), Just(REG_EXPAND_SZ)], wide: bool, room in 0u32..60) {
        let mut machine = Machine::new();
        let base = machine.base();
        let (key, _) = machine.create(base, "k", 0x3);
        prop_assert_eq!(machine.store(key, &name, (kind, &text)), 0);
        let chars = if wide { Encoding::Wide } else { Encoding::Ansi };
        machine.spell(chars, NAME, &name.to_ascii_uppercase());
        let query = |machine: &mut Machine, data| {
            machine.set(SIZE, room);
            machine.set(OUT, UNTOUCHED);
            let args = (key, NAME, NULL, OUT, data, SIZE);
            let done = if wide { reg_query_value_ex::<Wide>(machine.keys(), args) } else { reg_query_value_ex::<Ansi>(machine.keys(), args) };
            (done.unwrap().value, machine.word(OUT), machine.word(SIZE))
        };
        let expected = machine.spell(chars, DATA, &text);
        prop_assert_eq!(query(&mut machine, NULL), (0, kind, expected));
        let fits = room >= expected;
        prop_assert_eq!(query(&mut machine, READ), (if fits { 0 } else { WinError::MORE_DATA.number() }, kind, expected));
        let length = usize::try_from(expected).unwrap();
        let read = machine.heap.guest().read_vec(READ, length).unwrap();
        let written = machine.heap.guest().read_vec(DATA, length).unwrap();
        prop_assert_eq!(read, if fits { written } else { vec![0xCC; length] });
        machine.spell(Encoding::Ansi, NAME, &name);
        prop_assert_eq!(reg_delete_value::<Ansi>(machine.keys(), (key, NAME)).unwrap().value, 0);
        prop_assert_eq!(reg_delete_value::<Ansi>(machine.keys(), (key, NAME)).unwrap().value, WinError::FILE_NOT_FOUND.number());
        machine.spell(chars, NAME, &name);
        prop_assert_eq!(query(&mut machine, NULL), (WinError::FILE_NOT_FOUND.number(), 0, 0));
    }

    /// 値を書く権利の無いハンドルは、何も書かず、除かない。
    #[test]
    fn a_reader_changes_nothing(text in "[a-z]{0,8}") {
        let mut machine = Machine::new();
        let base = machine.base();
        let (writer, _) = machine.create(base, "k", 0x3);
        machine.store(writer, "v", (REG_SZ, &text));
        let (reader, _) = machine.create(base, "k", 0x1);
        let id = machine.keys().lookup(reader, Need::Nothing).unwrap().unwrap().at.id();
        let before = machine.registry.node(id).unwrap().values.clone();
        prop_assert_eq!(machine.store(reader, "v", (REG_SZ, "other")), WinError::ACCESS_DENIED.number());
        machine.spell(Encoding::Ansi, NAME, "v");
        prop_assert_eq!(reg_delete_value::<Ansi>(machine.keys(), (reader, NAME)).unwrap().value, WinError::ACCESS_DENIED.number());
        prop_assert_eq!(&machine.registry.node(id).unwrap().values, &before);
    }
}
