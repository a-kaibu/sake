use std::collections::BTreeMap;

use proptest::prelude::*;
use sake_kernel32_core::handles::key::MAXIMUM_ALLOWED;
use sake_winapi::args::Hkey;
use sake_winapi::encoding::Encoding;

use crate::delete::reg_delete_key;
use crate::keys::{Ansi, HKEY_LOCAL_MACHINE, Need, PREDEFINED_FIRST};
use crate::open::reg_open_key;
use crate::testing::{Machine, NAME, OUT, USER};
use crate::tree::{Data, REG_SZ, units};
use crate::values::reg_delete_value;

/// 両方の側の下の、試すキー。
const PATH: &str = "Software\\Classes\\sakeprobe";

/// 値を一つ扱う操作。
#[derive(Clone, Debug)]
enum Step {
    User(usize, u8),
    Machine(usize, u8),
    Merged(usize, u8),
    Delete(usize),
}

const NAMES: [&str; 3] = ["a", "b", "c"];

fn step() -> impl Strategy<Value = Step> {
    let value = (0..NAMES.len(), 0..4u8);
    prop_oneof![
        value.clone().prop_map(|(name, text)| Step::User(name, text)),
        value.clone().prop_map(|(name, text)| Step::Machine(name, text)),
        value.prop_map(|(name, text)| Step::Merged(name, text)),
        (0..NAMES.len()).prop_map(Step::Delete),
    ]
}

/// 側のキーを作る。`present` でなければ、作って消して、無いと分かる形にする。
fn side(machine: &mut Machine, root: Hkey, present: bool) -> Option<Hkey> {
    let (key, _) = machine.create(root, PATH, MAXIMUM_ALLOWED);
    if !present {
        machine.spell(Encoding::Ansi, NAME, PATH);
        assert_eq!(reg_delete_key::<Ansi>(machine.keys(), (root, NAME)).unwrap().value, 0);
    }
    present.then_some(key)
}

proptest! {
    /// 重ねたキーの値は利用者の側が勝ち、書くのは利用者の側 (無ければマシンの側)、消すのはその値を持つ側。
    #[test]
    fn the_merged_values_follow_the_two_sides(present in prop_oneof![Just((true, true)), Just((true, false)), Just((false, true))], steps in prop::collection::vec(step(), 0..12)) {
        let mut machine = Machine::new();
        let local = Hkey(HKEY_LOCAL_MACHINE);
        let user = side(&mut machine, USER, present.0);
        let system = side(&mut machine, local, present.1);
        machine.spell(Encoding::Ansi, NAME, "sakeprobe");
        prop_assert_eq!(reg_open_key::<Ansi>(machine.keys(), (Hkey(PREDEFINED_FIRST), NAME, sake_winapi::portable::HandleOut::narrow(OUT))).unwrap().value, 0);
        let merged = Hkey(machine.word(OUT));
        let mut sides: [Option<BTreeMap<usize, u8>>; 2] = [user.map(|_| BTreeMap::new()), system.map(|_| BTreeMap::new())];
        for step in steps {
            match step {
                Step::User(name, text) | Step::Machine(name, text) => {
                    let at = usize::from(matches!(step, Step::Machine(..)));
                    let key = [user, system][at];
                    if let (Some(key), Some(values)) = (key, sides[at].as_mut()) {
                        prop_assert_eq!(machine.store(key, NAMES[name], (REG_SZ, &text.to_string())), 0);
                        values.insert(name, text);
                    }
                }
                Step::Merged(name, text) => {
                    prop_assert_eq!(machine.store(merged, NAMES[name], (REG_SZ, &text.to_string())), 0);
                    sides.iter_mut().flatten().next().unwrap().insert(name, text);
                }
                Step::Delete(name) => {
                    machine.spell(Encoding::Ansi, NAME, NAMES[name]);
                    let done = reg_delete_value::<Ansi>(machine.keys(), (merged, NAME)).unwrap().value;
                    let held = sides.iter_mut().flatten().find(|values| values.contains_key(&name));
                    prop_assert_eq!(done == 0, held.is_some());
                    held.map(|values| values.remove(&name));
                }
            }
            for (name, spelled) in NAMES.iter().enumerate() {
                let mut keys = machine.keys();
                let opened = keys.lookup(merged, Need::Query).unwrap().unwrap();
                let found = keys.value(opened.at, &units(spelled)).unwrap().map(|value| value.data.clone());
                let expected = sides.iter().flatten().find_map(|values| values.get(&name));
                let expected = expected.map(|text| Data::Text(crate::tree::TextKind::Plain, units(&format!("{text}\0"))));
                prop_assert_eq!(found, expected);
            }
        }
    }
}
