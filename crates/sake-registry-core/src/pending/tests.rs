use proptest::prelude::*;
use sake_kernel32_core::files::chars::Chars;

use super::*;
use crate::testing::{DATA, Machine, NAME};

proptest! {
    /// 予定は足した順に、元と先を 0 で終えて並び、値の終わりにもう一つ 0 がある。
    #[test]
    fn postponed_pairs_queue_in_order(pairs in prop::collection::vec(("[a-z]{1,5}", "[a-z]{0,5}", 0u32..2), 1..4)) {
        let mut machine = Machine::new();
        for (source, target, present) in &pairs {
            machine.spell(Chars::Wide, NAME, source);
            machine.spell(Chars::Wide, DATA, target);
            prop_assert_eq!(postpone_rename(machine.keys(), (NAME, DATA, Flags(*present))), Ok(Answer::new(*present)));
        }
        let root = machine.keys().root(Root::Machine);
        let key = machine.registry.path(root, &SESSION_MANAGER);
        let expected: String = pairs.iter().map(|(source, target, _)| format!("{source}\0{target}\0")).chain(["\0".to_owned()]).collect();
        let node = machine.registry.node(key).unwrap();
        prop_assert_eq!(node.named(&units(PENDING)).map(|value| &value.data), Some(&Data::Text(TextKind::Multi, units(&expected))));
        prop_assert_eq!(node.written, Some(1));
    }
}
