use proptest::prelude::*;
use sake_winapi::args::{Flags, Number, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Operation};

use super::{CoGetClassObject, CoRegisterClassObject, CoRevokeClassObject};
use crate::activate::CoCreateInstance;
use crate::coinit::leave::CoUninitialize;
use crate::registry::world::{CLSID, IID, OBJECTS, OUT, World};

/// 一回の呼び出し。クラスは 1 から 3 の番号、オブジェクトは [`OBJECTS`] の始めの三つ。
#[derive(Clone, Copy, Debug)]
enum Turn {
    Register { class: u8, object: usize, once: bool },
    Revoke(usize),
    Get(u8),
    Create(u8),
}

fn turn() -> impl Strategy<Value = Turn> {
    prop_oneof![
        (1_u8..4, 0_usize..3, any::<bool>()).prop_map(|(class, object, once)| Turn::Register { class, object, once }),
        (0_usize..4).prop_map(Turn::Revoke),
        (1_u8..4).prop_map(Turn::Get),
        (1_u8..4).prop_map(Turn::Create),
    ]
}

/// 模型の登録。
#[derive(Clone, Copy, Debug)]
struct Row {
    class: u8,
    object: u32,
    once: bool,
    spent: bool,
    cookie: u32,
}

proptest! {
    /// 任意の順の登録・取り出し・作成・取り消しで、登録は参照を一つずつ持ち、渡した口だけが呼んだ人に残る。最後の CoUninitialize は
    /// 登録の参照を全て返す。
    #[test]
    fn a_registration_holds_one_reference(turns in prop::collection::vec(turn(), 0..12)) {
        let mut world = World::new();
        let mut rows: Vec<Row> = Vec::new();
        for turn in turns {
            match turn {
                Turn::Register { class, object, once } => {
                    world.put(CLSID, &[class; 16]);
                    let object = OBJECTS.get(object).copied().unwrap();
                    let args = (CLSID, Va::new(object), ValueType(1), Flags(u32::from(!once)), OUT);
                    prop_assert_eq!(world.run::<CoRegisterClassObject>(args, World::plain).value, 0);
                    rows.push(Row { class, object, once, spent: false, cookie: world.word(OUT) });
                }
                Turn::Revoke(row) => {
                    let row = if row < rows.len() { Some(rows.remove(row)) } else { None };
                    let cookie = row.map_or(0xFFFF, |row| row.cookie);
                    let before = world.held();
                    prop_assert_eq!(world.run::<CoRevokeClassObject>((Number(cookie),), World::plain).value, 0);
                    prop_assert_eq!(before == world.held(), row.is_none());
                }
                Turn::Get(class) | Turn::Create(class) => {
                    world.put(CLSID, &[class; 16]);
                    if !rows.iter().any(|row| row.class == class && !row.spent) {
                        continue;
                    }
                    let made = matches!(turn, Turn::Create(_));
                    let answer = if made {
                        world.run::<CoCreateInstance>((CLSID, Va::new(0), ValueType(1), IID, OUT), World::errand)
                    } else {
                        world.run::<CoGetClassObject>((CLSID, ValueType(1), Va::new(0), IID, OUT), World::plain)
                    };
                    prop_assert_eq!((answer.value, world.error), (0, Some(0x36B7)));
                    let given = world.word(OUT);
                    if made {
                        prop_assert_eq!(given, OBJECTS[3]);
                    } else {
                        prop_assert!(rows.iter().any(|row| row.object == given && row.class == class && !row.spent));
                    }
                    if let Some(row) = rows.iter_mut().find(|row| row.class == class && !row.spent && (made || row.object == given)) && row.once {
                        row.spent = true;
                    }
                    world.count(given, -1);
                }
            }
            for object in OBJECTS {
                let expected = rows.iter().filter(|row| row.object == object).count();
                prop_assert_eq!(world.counts.get(&object).copied().unwrap_or(0), i64::try_from(expected).unwrap());
            }
        }
        prop_assert_eq!(world.run::<CoUninitialize>((), World::errand).value, 0);
        prop_assert_eq!(world.held(), Vec::new());
        prop_assert!(!world.com.initialized(crate::registry::world::thread()));
    }

    /// 初期化していないスレッドは、登録も取り出しもできず、他のスレッドの居ない表にも触れない。
    #[test]
    fn an_uninitialized_thread_is_turned_away(cookie in any::<u32>()) {
        let mut world = World::new();
        world.com.entered.clear();
        prop_assert_eq!(world.run::<CoRevokeClassObject>((Number(cookie),), World::plain).value, 0x8004_01F0);
        let args = (CLSID, Va::new(OBJECTS[0]), ValueType(1), Flags(1), OUT);
        prop_assert_eq!(world.run::<CoRegisterClassObject>(args, World::plain).value, 0x8004_01F0);
        prop_assert!(world.classes.table.is_empty());
        let missing = (CLSID, Va::new(0), ValueType(1), Flags(1), OUT);
        prop_assert!(matches!(CoRegisterClassObject::start(world.state(), missing), Err(Halt::Refused(_))));
    }
}
