//! Objective-C の表を持つファイルを組み、組んだ値が返ることを確かめる。

mod build;
mod segment;

use proptest::prelude::*;

use super::{Unreadable, objc};
use crate::linking::tests::put;
use build::{Definition, Member, Plan, build, expected, plan};
use segment::{BASE, DATA};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn tables_read_back_as_built(plan in plan()) {
        let (file, mut answer) = build(&plan);
        let read = objc(&file).unwrap();
        prop_assert!(expected(&plan, &read));
        for (constant, at) in read.constants.iter().zip(0_u64..) {
            prop_assert_eq!(constant.at, read.constants.first().map_or(0, |first| first.at).saturating_add(at.saturating_mul(32)));
        }
        answer.constants.clone_from(&read.constants);
        prop_assert_eq!(read, answer);
    }

    /// どのバイトを変えても、止まらずに答える。
    #[test]
    fn any_changed_byte_is_answered(plan in plan(), changes in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..6)) {
        let (mut file, _) = build(&plan);
        for (at, value) in changes {
            let at = DATA.saturating_add(at.index(file.len().saturating_sub(DATA)));
            file[at] = value;
        }
        if let Ok(read) = objc(&file) {
            prop_assert!(read.classes.len() <= file.len() / 8);
        }
    }
}

/// 一つのクラスと一つの定数。
fn small_plan() -> Plan {
    let member = Member { name: "run".to_owned(), imp: 0 };
    let class = Definition { name: "App".to_owned(), imported: true, size: 16, methods: vec![member], class_methods: Vec::new(), ivars: vec![(Some("_a".to_owned()), 8)] };
    Plan { classes: vec![class], categories: Vec::new(), selectors: vec!["run".to_owned()], constants: vec![vec![0x61]], relative: false, loads: false }
}

#[test]
fn a_broken_table_is_refused() {
    let plan = small_plan();
    let (file, _) = build(&plan);
    let read = objc(&file).unwrap();
    let class = read.classes.first().unwrap();
    let constant = read.constants.first().unwrap().at;
    let inside = |at: u64| usize::try_from(at.saturating_sub(BASE)).unwrap();
    let changed = |at: usize, bytes: &[u8]| {
        let mut file = file.clone();
        put(&mut file, at, bytes);
        objc(&file).unwrap_err()
    };
    assert_eq!(changed(inside(constant) + 8, &[1]), Unreadable::Constant(constant));
    // 定数の中身の長さが、ファイルを越える
    assert!(matches!(changed(inside(constant) + 24, &[0, 0, 0, 1]), Unreadable::Outside(_)));
    // クラスの番地の欄は鎖の一つで、下の位置を変えると、表の外か形の違う所を指す
    assert!(matches!(changed(inside(class.at) + 32, &[0xF1, 0xFF, 0xFF]), Unreadable::Swift(_) | Unreadable::Outside(_) | Unreadable::Pointer(_)));
    assert!(matches!(objc(&[0; 32]), Err(Unreadable::Linking(_))));
}

#[test]
fn a_method_list_of_a_wrong_shape_is_refused() {
    let plan = small_plan();
    let (file, _) = build(&plan);
    // 要素の大きさ 24 と旗 3 の欄
    let head = [27_u8, 0, 0, 0, 1, 0, 0, 0];
    let at = file.windows(head.len()).position(|window| window == head).unwrap();
    for bytes in [[16_u8, 0, 0, 0], [24, 0, 1, 0], [24, 0, 0, 0x40]] {
        let mut file = file.clone();
        put(&mut file, at, &bytes);
        assert!(matches!(objc(&file), Err(Unreadable::List(_))));
    }
    let mut many = file.clone();
    put(&mut many, at.saturating_add(4), &u32::MAX.to_le_bytes());
    assert!(matches!(objc(&many), Err(Unreadable::List(_))));
}

/// 同じ一覧を指すクラスが多くても、読む要素の数はファイルの大きさまで。
#[test]
fn shared_lists_are_counted_once_per_use() {
    let method = |number: usize| Member { name: format!("m{number}"), imp: 0 };
    let shared: Vec<Member> = (0..600).map(method).collect();
    let mut plan = small_plan();
    plan.categories = vec![("A".to_owned(), shared, Vec::new())];
    let (file, _) = build(&plan);
    let read = objc(&file).unwrap();
    let section = read.selectors.first().unwrap().at;
    // セレクタのセクションを、ファイルの大きさを越える数の要素に広げる
    let header = file.windows(13).position(|window| window == b"__objc_selref").unwrap();
    let mut wide = file.clone();
    put(&mut wide, header.saturating_add(40), &u64::MAX.to_le_bytes());
    assert_eq!(objc(&wide), Err(Unreadable::List(section)));
}
