//! 登録の表の試験。

use super::*;
use proptest::prelude::*;

/// 表と同じことを、登録の列を新しい順にたどって行う、遅くて明らかな形。
#[derive(Default)]
struct List {
    /// (クッキー, クラス, オブジェクト, 見える, 遠い, 一度きり)。登録の順。
    rows: Vec<(u32, Clsid, u32, bool, bool, bool)>,
    /// 登録したクラス。
    seen: Vec<Clsid>,
    /// 渡したクッキーの数。
    count: u32,
}

/// 一つの操作。
#[derive(Debug, Clone)]
enum Op {
    Register(u8, u32, u32, u32),
    Take(u8),
    Revoke(u32),
    Drain,
}

fn class(number: u8) -> Clsid {
    [number; 16]
}

fn operations() -> impl Strategy<Value = Vec<Op>> {
    let contexts = prop_oneof![Just(0u32), Just(1), Just(4), Just(5), Just(8), Just(0x10), Just(0x11)];
    let one = prop_oneof![
        4 => (0u8..3, any::<u32>(), contexts, 0u32..7).prop_map(|(c, o, x, f)| Op::Register(c, o, x, f)),
        4 => (0u8..3).prop_map(Op::Take),
        2 => (0u32..12).prop_map(Op::Revoke),
        1 => Just(Op::Drain),
    ];
    proptest::collection::vec(one, 0..40)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_table_agrees_with_a_list(ops in operations()) {
        let mut table = Table::default();
        let mut list = List::default();
        for op in ops {
            match op {
                Op::Register(number, object, context, flags) => {
                    list.count = list.count.checked_add(1).unwrap_or(0);
                    let visible = [0u32, 1, 2, 3].contains(&flags) && (context % 2 == 1 || flags == 1 || flags == 3);
                    let local = [4, 5].contains(&context);
                    list.rows.push((list.count, class(number), object, visible, local, flags == 0 || flags == 4));
                    list.seen.push(class(number));
                    prop_assert_eq!(table.register(class(number), object, Terms { context, flags }), Some(list.count));
                }
                Op::Take(number) => {
                    let mut expected = None;
                    for row in list.rows.iter_mut().rev() {
                        if expected.is_none() && row.1 == class(number) && row.3 {
                            expected = Some(row.2);
                            row.3 = !row.5;
                        }
                    }
                    prop_assert_eq!(table.take(&class(number)), expected);
                }
                Op::Revoke(cookie) => {
                    let expected = list.rows.iter().find(|row| row.0 == cookie).map(|row| row.2);
                    list.rows.retain(|row| row.0 != cookie);
                    prop_assert_eq!(table.revoke(cookie), expected);
                }
                Op::Drain => {
                    let expected: Vec<u32> = list.rows.iter().rev().map(|row| row.2).collect();
                    list.rows.clear();
                    prop_assert_eq!(table.drain(), expected);
                }
            }
            prop_assert_eq!(table.is_empty(), list.rows.is_empty());
            for number in 0u8..3 {
                prop_assert_eq!(table.serves_locally(&class(number)), list.rows.iter().any(|row| row.1 == class(number) && row.4));
                prop_assert_eq!(table.knows(&class(number)), list.seen.contains(&class(number)));
            }
        }
    }
}

#[test]
fn the_checks_follow_windows() {
    for context in [0, 1, 4, 5, 8, 0x10, 0x11] {
        for flags in 0..7 {
            assert_eq!(check(Terms { context, flags }), Check::Accept);
        }
        assert_eq!(check(Terms { context, flags: 0x10 }), Check::Agile);
        for flags in [8, 0x20, 0x100] {
            assert_eq!(check(Terms { context, flags }), Check::Refuse);
        }
        for flags in [7, 9, 0x40] {
            assert_eq!(check(Terms { context, flags }), Check::Unmeasured);
        }
    }
    for context in [2, 3, 0x100, 0x8000_0001] {
        assert_eq!(check(Terms { context, flags: 1 }), Check::Refuse);
    }
    assert_eq!(check(Terms { context: 0x17, flags: 1 }), Check::Unmeasured);
}

#[test]
fn a_spent_table_gives_no_cookie() {
    let mut table = Table { issued: u32::MAX, ..Table::default() };
    assert_eq!(table.register(class(1), 1, Terms { context: 1, flags: 1 }), None);
    assert!(table.is_empty());
}
