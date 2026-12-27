//! ハンドルの表 を、数値から指すものへの写像の模型と比べる。開く・閉じる・
//! 引くの任意の並びで、数値は 4 の倍数で、開いている間は一意で、閉じた数値は後から閉じたものから
//! 再利用し、閉じた数値を閉じても引いても何も変えない。

use sake_ordered::BTreeMap;

use proptest::prelude::*;
use super::{Handle, Handles, Object, ThreadRef};

#[derive(Clone, Debug)]
enum Op {
    Insert(u32),
    Remove(u32),
    Get(u32),
    Inherit(u32, bool),
    Clear,
    HandDown(u32),
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        4 => any::<u32>().prop_map(Op::Insert),
        3 => (0u32..64).prop_map(Op::Remove),
        2 => (0u32..64).prop_map(Op::Get),
        2 => (0u32..64, any::<bool>()).prop_map(|(slot, inherit)| Op::Inherit(slot, inherit)),
        1 => Just(Op::Clear),
        1 => (0u32..64).prop_map(Op::HandDown),
    ]
}

proptest! {
    #[test]
    fn handles_follow_the_map_model(ops in prop::collection::vec(op(), 0..80)) {
        let mut table = Handles::default();
        let mut model: BTreeMap<u32, Object> = BTreeMap::new();
        // 閉じた数値 (後から閉じたものが最後)。
        let mut closed: Vec<u32> = Vec::new();
        let mut inherited: BTreeMap<u32, bool> = BTreeMap::new();
        for op in ops {
            match op {
                Op::Insert(id) => {
                    let handle = table.insert(Object::Thread(ThreadRef { id, access: id }));
                    let Some(Handle(value)) = handle else { return Err(TestCaseError::fail("数値を表せた")) };
                    prop_assert_eq!(value % 4, 0);
                    prop_assert!(value != 0 && !model.contains_key(&value));
                    if let Some(reused) = closed.pop() {
                        prop_assert_eq!(value, reused);
                    }
                    model.insert(value, Object::Thread(ThreadRef { id, access: id }));
                }
                Op::Remove(slot) => {
                    let value = slot.saturating_mul(4);
                    let removed = table.remove(Handle(value));
                    let expected = model.remove(&value);
                    prop_assert_eq!(removed, expected);
                    inherited.remove(&value);
                    if expected.is_some() {
                        closed.push(value);
                    }
                }
                Op::Inherit(slot, inherit) => {
                    let value = slot.saturating_mul(4);
                    table.set_inherited(Handle(value), inherit);
                    if model.contains_key(&value) {
                        inherited.insert(value, inherit);
                    }
                }
                Op::Get(slot) => {
                    let value = slot.saturating_mul(4);
                    prop_assert_eq!(table.get(Handle(value)), model.get(&value).copied());
                    let inherit = model.get(&value).map(|_| inherited.get(&value).copied().unwrap_or(false));
                    prop_assert_eq!(table.inherited(Handle(value)), inherit);
                    // 下位 2 ビットは無視する。
                    prop_assert_eq!(table.get(Handle(value | 3)), model.get(&value).copied());
                }
                Op::HandDown(slot) => {
                    // 子の表は、印のある欄と名指しした欄だけを同じ数値で持つ。
                    let also = slot.saturating_mul(4);
                    let child = table.handed_down(&[Handle(also)]);
                    for (&value, &object) in &model {
                        let kept = value == also || inherited.get(&value).copied().unwrap_or(false);
                        prop_assert_eq!(child.get(Handle(value)), kept.then_some(object));
                    }
                }
                Op::Clear => {
                    table.clear();
                    model.clear();
                    inherited.clear();
                    closed.clear();
                }
            }
            prop_assert_eq!(table.len(), model.len());
            prop_assert_eq!(table.is_empty(), model.is_empty());
        }
    }
}
