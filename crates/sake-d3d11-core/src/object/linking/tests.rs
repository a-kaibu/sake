//! クラスの結び付きを作る方法の性質の試験。

use proptest::prelude::*;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Guest;

use super::super::testing::{OUT, THIS, a_device, memory, table};
use super::*;

proptest! {
    #[test]
    fn a_linkage_belongs_to_its_device(other in 1u32..0x800) {
        let objects = table(a_device());
        let mut memory = memory(0);
        let creating = Creating { objects: &objects, guest: Guest::sole(&mut memory) };
        let asked = CreateClassLinkage::start(creating, (ComObject(THIS), Va::new(OUT)));
        let owned = matches!(asked, Ok(Step::Ask(Making { which: Which::New { parents, held, .. }, .. }, _)) if parents.len() == 1 && held.is_empty());
        prop_assert!(owned);
        let creating = Creating { objects: &objects, guest: Guest::sole(&mut memory) };
        prop_assert!(CreateClassLinkage::start(creating, (ComObject(other), Va::new(OUT))).is_err());
    }
}
