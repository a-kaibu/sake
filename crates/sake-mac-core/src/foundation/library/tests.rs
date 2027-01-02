//! 名前と番地の表の形。機械語とメソッドの働きは、sake-mac の実行の試験で確かめる。

use proptest::prelude::*;

use super::{Functions, Pools, Root, framework};
use crate::libsystem::PAGE;
use crate::objc::Runtime;

const FUNCTIONS: Functions = Functions { pools: Pools { push: 0x60, pop: 0x70 }, releasing: super::Releasing { release: 0x80, dealloc: 0x90 } };

#[test]
fn every_name_has_its_place() {
    let (base, object) = (0x10_0000, 0x50);
    let framework = framework(base, Root(object), FUNCTIONS);
    let page = u64::try_from(PAGE).unwrap();
    assert!(framework.code.len() <= PAGE && framework.data.len() <= PAGE);
    for (name, at) in &framework.symbols {
        assert_eq!(framework.find(name), Some(*at));
        // (`NSLog`、矩形、時計、辞書、ゾーンの関数はコードで、他の名前はデータ)
        let functions: [&[u8]; 12] = [b"_NSStringFromSelector", b"_NSLog", b"_NSEqualRects", b"_NSEqualSizes", b"_NSIntersectsRect", b"_NSPointInRect", b"_NSDivideRect", b"_CFAbsoluteTimeGetCurrent", b"_CFDictionaryGetValue", b"_NSDefaultMallocZone", b"_NSCreateZone", b"_NSRecycleZone"];
        let start = if functions.contains(name) { base } else { base + page };
        assert!((start..start + page).contains(at));
    }
    assert_eq!(framework.find(b"_NSArrayNone"), None);
    let [string, constant, ..] = &framework.classes;
    for (_, imp) in string.methods.iter().chain(&string.class_methods) {
        assert!((base..base + page).contains(imp) && imp % 16 == 0);
    }
    let root = crate::objc::Definition { at: object, meta: 0x60, instance_size: 8, ..crate::objc::Definition::default() };
    let (runtime, slides) = Runtime::new(&[root, string.clone(), constant.clone()], &[]).unwrap();
    assert!(slides.is_empty());
    // 定数の文字列は `NSString` のメソッドを受ける
    for (name, imp) in &string.methods {
        assert_eq!(runtime.lookup(constant.at, name), Some(*imp));
    }
}

proptest! {
    /// どこに置いても、名前と機械語は同じ枚数の頁の同じ場所にあり、クラスの最初の語はメタクラスを指す。
    #[test]
    fn a_framework_moves_with_its_base(page in 0_u64..1 << 34, object: u64) {
        let (home, base) = (framework(0, Root(object), FUNCTIONS), page << 12);
        let moved = framework(base, Root(object), FUNCTIONS);
        let shifted = |at: u64| at.checked_add(base);
        prop_assert_eq!(moved.code.len(), home.code.len());
        for ((name, at), (same, from)) in moved.symbols.iter().zip(&home.symbols) {
            prop_assert_eq!((name, Some(*at)), (same, shifted(*from)));
        }
        let word = |at: u64| at.checked_sub(base).and_then(|at| at.checked_sub(u64::try_from(PAGE).ok()?)).and_then(|at| usize::try_from(at).ok()).and_then(|at| moved.data.get(at..)?.first_chunk::<8>()).map(|word| u64::from_le_bytes(*word));
        for (class, from) in moved.classes.iter().zip(&home.classes) {
            prop_assert_eq!((Some(class.at), Some(class.meta)), (shifted(from.at), shifted(from.meta)));
            prop_assert_eq!(word(class.at), Some(class.meta));
            for ((name, imp), (same, from)) in class.methods.iter().zip(&from.methods) {
                prop_assert_eq!((name, Some(*imp)), (same, shifted(*from)));
            }
        }
        prop_assert_eq!(moved.classes.each_ref().map(|class| class.superclass), [Some(object), Some(moved.classes[0].at), Some(object), Some(object), Some(object), Some(object), Some(object), Some(object), Some(moved.classes[7].at), Some(moved.classes[5].at), Some(object), Some(object), Some(moved.classes[11].at), Some(object), Some(moved.classes[0].at), Some(object), Some(object), Some(object), Some(object), Some(object)]);
    }
}
