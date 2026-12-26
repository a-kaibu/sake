//! 名前と番地の表の形。機械語とメソッドの働きは、sake-mac の実行の試験で確かめる。

use super::{Root, framework};
use crate::libsystem::PAGE;
use crate::objc::Runtime;

#[test]
fn every_name_has_its_place() {
    let (base, object) = (0x10_0000, 0x50);
    let framework = framework(base, Root(object));
    let page = u64::try_from(PAGE).unwrap();
    assert!(framework.code.len() <= PAGE && framework.data.len() <= PAGE);
    for (name, at) in &framework.symbols {
        assert_eq!(framework.find(name), Some(*at));
        assert!((base + page..base + 2 * page).contains(at));
    }
    assert_eq!(framework.find(b"_NSLog"), None);
    let [string, constant] = &framework.classes;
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
