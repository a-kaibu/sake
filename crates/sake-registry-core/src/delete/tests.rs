use crate::keys::{Need, Unusable};
use proptest::prelude::*;

use super::*;
use crate::keys::{Ansi, Opened};
use crate::testing::{Machine, NAME, NULL};
use crate::tree::REG_SZ;

/// キー `under` の下の `name` を消した答え。
fn deleted(machine: &mut Machine, under: Hkey, name: &str) -> u32 {
    machine.spell(Encoding::Ansi, NAME, name);
    reg_delete_key::<Ansi>(machine.keys(), (under, NAME)).unwrap().value
}

proptest! {
    /// 子のあるキーは一つでは消えず、子から順に消せば消える。消したキーのハンドルは使えない。
    #[test]
    fn only_a_leaf_is_deleted_alone(path in prop::collection::vec("[a-c]{1,3}", 1..4)) {
        let mut machine = Machine::new();
        let base = machine.base();
        let (leaf, _) = machine.create(base, &path.join("\\"), 0);
        for depth in (1..=path.len()).rev() {
            for upper in 1..depth {
                prop_assert_eq!(deleted(&mut machine, base, &path[..upper].join("\\")), WinError::ACCESS_DENIED.number());
            }
            prop_assert_eq!(deleted(&mut machine, base, &path[..depth].join("\\")), 0);
            prop_assert_eq!(deleted(&mut machine, base, &path[..depth].join("\\")), WinError::FILE_NOT_FOUND.number());
        }
        prop_assert!(matches!(machine.keys().lookup(leaf, Need::Nothing), Ok(Err(Unusable::Refused(_)))));
        prop_assert_eq!(reg_delete_key::<Ansi>(machine.keys(), (base, NULL)).unwrap().value, WinError::INVALID_PARAMETER.number());
    }

    /// 名前のあるときはキーごと、無いときは中身だけが消える。値を書く権利の無いハンドルは、値だけを残す。
    #[test]
    fn a_tree_is_deleted_whole(children in prop::collection::vec("[a-c]{1,3}(\\\\[a-c]{1,3}){0,2}", 0..5), named: bool, rights in prop_oneof![Just(1u32), Just(3)]) {
        let mut machine = Machine::new();
        let base = machine.base();
        let (top, _) = machine.create(base, "top", 0x3);
        for child in &children {
            machine.create(top, child, 0);
        }
        prop_assert_eq!(machine.store(top, "v", (REG_SZ, "x")), 0);
        machine.now = 9;
        let (key, _) = machine.create(base, "top", rights);
        machine.spell(Encoding::Ansi, NAME, "top");
        let done = reg_delete_tree::<Ansi>(machine.keys(), if named { (base, NAME) } else { (key, NULL) }).unwrap().value;
        let user = machine.keys().lookup(base, Need::Nothing).unwrap().unwrap().at.id();
        let left = machine.registry.child(user, &crate::tree::units("top"));
        if named {
            prop_assert_eq!((done, left), (0, None));
        } else {
            let kept = usize::from(rights == 1);
            prop_assert_eq!(done, if rights == 1 { WinError::ACCESS_DENIED.number() } else { 0 });
            let Opened { at, .. } = machine.keys().lookup(top, Need::Nothing).unwrap().unwrap();
            let node = machine.registry.node(at.id()).unwrap();
            prop_assert_eq!((node.children.len(), node.values.len()), (0, kept));
        }
    }
}
