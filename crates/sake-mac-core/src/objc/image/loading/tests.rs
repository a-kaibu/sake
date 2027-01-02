//! `+load` の順を、上のクラスを辿り直す遅い数え方と比べる。

use proptest::prelude::*;
use sake_macho::{Class, Load, Method, Objc, Target};

use super::load_methods;

/// `number` 番のクラスの番地と、その `+load` の実装。
fn at(number: usize) -> u64 {
    0x100 + u64::try_from(number).unwrap() * 8
}

proptest! {
    /// 後回しにしないクラスは一度だけ呼ばれ、後回しにしない上のクラスはいつも先。カテゴリは全てのクラスの後。
    #[test]
    fn superclasses_come_first(parents in proptest::collection::vec(proptest::option::of(0_usize..8), 1..8), listed in proptest::collection::vec(any::<bool>(), 8), order in proptest::collection::vec(0_usize..8, 0..12), slide in 0_u64..0x1000) {
        let mut objc = Objc::default();
        for (number, parent) in parents.iter().enumerate() {
            let above = parent.filter(|parent| *parent < number).map(|parent| Target::Local(at(parent)));
            let imp = [Method { name: b"load", imp: at(number).wrapping_add(1), types: b"" }];
            objc.classes.push(Class { at: at(number), superclass: above, class_methods: imp.to_vec(), ..Class::default() });
        }
        for number in order.iter().filter(|number| **number < parents.len() && listed[**number]) {
            objc.loads.push(Load::Class(at(*number)));
        }
        let calls = load_methods(&objc, slide, |_| None).unwrap();
        let called: Vec<u64> = calls.iter().map(|call| call.class.wrapping_sub(slide)).collect();
        // 後回しにしない一覧にあるクラスと、ちょうど一度ずつ
        let mut wanted: Vec<u64> = objc.loads.iter().filter_map(|load| match load { Load::Class(class) => Some(*class), Load::Category(_) => None }).collect();
        wanted.sort_unstable();
        wanted.dedup();
        let mut sorted = called.clone();
        sorted.sort_unstable();
        prop_assert_eq!(sorted, wanted);
        for (place, class) in called.iter().enumerate() {
            let mut number = parents.iter().enumerate().find(|(number, _)| at(*number) == *class).unwrap().0;
            while let Some(parent) = parents[number].filter(|parent| *parent < number) {
                let earlier = called[..place].contains(&at(parent));
                prop_assert!(earlier || !called.contains(&at(parent)));
                number = parent;
            }
        }
    }
}
