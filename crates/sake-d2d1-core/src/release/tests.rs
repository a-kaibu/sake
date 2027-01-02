use proptest::prelude::*;
use sake_d3d11_core::lives::{Kind, Objects};
use sake_ordered::BTreeMap;

use super::*;
use crate::tests::put;

/// 番地ごとの、参照の数と持つ物。区画は物の番地の一つ。
struct Table(BTreeMap<u32, (u32, Going)>);

impl Releasing for Table {
    fn going(&self, at: u32) -> Option<Going> {
        self.0.get(&at).map(|(_, going)| going.clone())
    }

    fn lower(&mut self, at: u32) -> Option<Lowered> {
        let (refs, _) = self.0.get_mut(&at)?;
        *refs = refs.checked_sub(1)?;
        if *refs != 0 {
            return Some(Lowered::Left(*refs));
        }
        self.0.remove(&at);
        Some(Lowered::Last(vec![at]))
    }

    fn shared(&self, device: u32) -> bool {
        self.0.values().any(|(_, going)| going.shares == Some(device))
    }
}

fn holding(holds: &[u32]) -> Going {
    Going { holds: holds.to_vec(), ..Going::default() }
}

/// 何も持たない dxgi の物。
#[derive(Clone)]
struct Outer;

impl Kind for Outer {
    fn holding(&self) -> Vec<Id> {
        Vec::new()
    }
}

/// dxgi の物の番号。
fn source() -> Id {
    Objects::default().place(Outer, Vec::new(), Vec::new()).unwrap()
}

#[test]
fn the_last_release_cleans_and_calls() {
    let source = source();
    let mut table = Table(BTreeMap::new());
    table.0.insert(1, (3, holding(&[])));
    table.0.insert(2, (1, Going { holds: vec![1], shares: Some(1), outside: Some((source, 2)), returns: vec![0x1000], block: None }));
    let mut memory: BTreeMap<u32, u8> = (0x1000..0x1020).map(|at| (at, 0)).collect();
    put(&mut memory, 0x1000, &[0x1010]);
    put(&mut memory, 0x1018, &[0x2002]);
    let droppings = Droppings { objects: &mut table, guest: Guest::sole(&mut memory) };
    let Step::Ask(Cleanup::Discard(effects), next) = Release::start(droppings, (ComObject(2),)).unwrap() else { panic!("後始末を頼む") };
    assert_eq!(effects, [Effect::Free(2), Effect::Return(source), Effect::Return(source), Effect::Free(1)]);
    let returned = Returned { value: 0, blocks: Vec::new() };
    let droppings = Droppings { objects: &mut table, guest: Guest::sole(&mut memory) };
    let Step::Ask(Cleanup::Call(invoke), next) = Release::resume(droppings, next, returned.clone()).unwrap() else { panic!("Release を呼ぶ") };
    assert_eq!(invoke.target, 0x2002);
    let droppings = Droppings { objects: &mut table, guest: Guest::sole(&mut memory) };
    assert_eq!(Release::resume(droppings, next, returned), Ok(Step::Done(Answer::new(0))));
    let droppings = Droppings { objects: &mut table, guest: Guest::sole(&mut memory) };
    assert!(Release::start(droppings, (ComObject(2),)).is_err());
}

proptest! {
    /// 一つずつ前の物を持つ列は、持たれた数だけ参照を足してあれば、後ろから放すと全て消えて、区画は一度ずつ空く。
    #[test]
    fn every_reference_is_returned(length in 1..8u32, extra in 1..4u32) {
        let mut table = Table(BTreeMap::new());
        for at in 1..=length {
            let holds = if at == 1 { Vec::new() } else { vec![at.wrapping_sub(1)] };
            table.0.insert(at, (1, holding(&holds)));
        }
        table.0.get_mut(&length).unwrap().0 = extra;
        for left in (0..extra).rev() {
            let cascade = released(&mut table, length).unwrap();
            prop_assert_eq!(cascade.left, left);
            let freed = if left == 0 { length } else { 0 };
            prop_assert_eq!(cascade.effects.len(), usize::try_from(freed).unwrap());
        }
        prop_assert!(table.0.is_empty());
    }
}
