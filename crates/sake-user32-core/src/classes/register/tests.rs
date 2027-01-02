//! クラスの登録の性質。

use sake_winapi::args::Ansi;
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::guest::Va;
use sake_winapi::portable::WndClassIn;
use sake_winapi::step::{Answer, Operation, Step};

use super::{RegisterClass, Registering};
use crate::atoms::{Atoms, FIRST_ATOM};
use crate::classes::{Class, ClassExtra};
use crate::testing::{guest_of, memory_at};

const WC: u32 = 0x0001_0000;
const NAME: u32 = 0x0001_0100;
const OWNER: u32 = 0x0040_0000;

struct Tables {
    classes: BTreeMap<u16, Class>,
    extras: BTreeMap<u16, ClassExtra>,
    atoms: Atoms,
    memory: BTreeMap<u32, u8>,
}

impl Tables {
    fn view(&mut self) -> Registering<'_> {
        Registering { classes: &mut self.classes, extras: &mut self.extras, atoms: &mut self.atoms, guest: guest_of(&mut self.memory) }
    }

    fn register(&mut self) -> Option<Answer> {
        let args = (WndClassIn::narrow(Va::new(WC)),);
        match RegisterClass::<Ansi, false>::start(self.view(), args) {
            Ok(Step::Done(answer)) => Some(answer),
            Ok(Step::Ask(_, next)) => match RegisterClass::<Ansi, false>::resume(self.view(), next, true) {
                Ok(Step::Done(answer)) => Some(answer),
                Ok(Step::Ask(..)) | Err(_) => None,
            },
            Err(_) => None,
        }
    }
}

proptest! {
    /// 同じモジュールの同じ名前は一度だけ登録でき、追加のバイトは頼んだ長さになる。
    #[test]
    fn wide_registration_keeps_one_owner_procedure_and_encoding(extra in 0_u32..64, procedure: u32) {
        let mut memory = memory_at(WC, &[0, procedure, extra, 0, OWNER, 0, 0, 0, 0, NAME]);
        memory.extend(memory_at(NAME, &[u32::from_le_bytes(*b"Ab\0\0")]));
        let mut tables = Tables { classes: BTreeMap::new(), extras: BTreeMap::new(), atoms: Atoms::default(), memory };
        let first = tables.register();
        let atom = first.map_or(0, |answer| answer.value);
        prop_assert!(atom >= u32::from(FIRST_ATOM));
        let again = tables.register();
        prop_assert!(again.is_some_and(|answer| answer.value == 0));
        prop_assert_eq!(tables.classes.len(), 1);
        let class = tables.classes.values().next();
        prop_assert!(class.is_some_and(|class| &*class.key == b"AB" && class.proc_addr == procedure));
        prop_assert_eq!(tables.extras.len(), usize::from(extra != 0));
    }
}
