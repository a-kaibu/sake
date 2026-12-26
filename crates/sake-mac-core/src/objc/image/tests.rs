//! 番地を持つ欄が全てずれ、取り込みは答えた番地になることを確かめる。

use proptest::prelude::*;
use sake_macho::{Category, Class, Ivar, Method, Objc, Target};

use super::definitions;

fn class(at: u64, superclass: Option<Target>) -> Class<'static> {
    let method = Method { name: b"run", types: b"v16@0:8", imp: at.wrapping_add(3) };
    let ivar = Ivar { slot: at.wrapping_add(4), offset: 8, name: b"_a", alignment: 3, size: 8 };
    Class { at, meta: at.wrapping_add(1), superclass, name: b"A", instance_start: 8, instance_size: 16, methods: vec![method], class_methods: vec![method], ivars: vec![ivar] }
}

proptest! {
    #[test]
    fn addresses_are_moved(at in any::<u64>(), slide in any::<u64>(), imported in any::<u64>(), addend in any::<u64>()) {
        let import = Target::Import { import: 1, addend };
        let objc = Objc {
            classes: vec![class(at, Some(import)), class(at, Some(Target::Local(at))), class(at, None)],
            categories: vec![Category { name: b"C", class: import, methods: vec![Method { name: b"x", types: b"", imp: at }], class_methods: Vec::new() }],
            ..Objc::default()
        };
        let (classes, extensions) = definitions(&objc, slide, |number| (number == 1).then_some(imported)).unwrap();
        let moved = at.wrapping_add(slide);
        let target = imported.wrapping_add(addend);
        prop_assert_eq!(classes.iter().map(|class| class.superclass).collect::<Vec<_>>(), [Some(target), Some(moved), None]);
        for class in &classes {
            prop_assert_eq!((class.at, class.meta), (moved, moved.wrapping_add(1)));
            prop_assert_eq!(&class.methods, &[(b"run".to_vec(), moved.wrapping_add(3))]);
            prop_assert_eq!(&class.class_methods, &class.methods);
            prop_assert_eq!(class.ivars[0].slot, moved.wrapping_add(4));
        }
        prop_assert_eq!(extensions[0].class, target);
        prop_assert_eq!(&extensions[0].methods, &[(b"x".to_vec(), moved)]);
        // 答えられない取り込みは、その番号で拒む
        prop_assert_eq!(definitions(&objc, slide, |_| None), Err(1));
    }
}
