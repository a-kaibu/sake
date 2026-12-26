//! 参照の数え方の性質。でたらめな順で作り、結び付け、手放して、どの時も数が持つ者の数と合うことを確かめる。

use super::{Cleanup, Id, Kind, Objects, Refused, Remains};
use crate::faces::Face;
use proptest::collection::vec;
use proptest::prelude::{ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, prop_oneof, proptest};
use proptest::test_runner::TestCaseError;
use sake_ordered::{BTreeMap, BTreeSet};

/// 模型の種類。結び付けた物の並びを持つ。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Thing {
    /// 作った順の名前。
    name: u32,
    /// 結び付けた物。
    bound: Vec<Id>,
}

impl Kind for Thing {
    fn holding(&self) -> Vec<Id> {
        self.bound.clone()
    }
}

/// ゲストのすること。番号は、できる相手の並びの中の位置 (並びの長さで割った余り)。
#[derive(Clone, Debug)]
enum Act {
    /// 持ち主と、内に持つ相手を選んで作る。
    Make(Vec<usize>, Vec<usize>),
    /// 参照を増やす。
    Retain(usize),
    /// ゲストの持つ参照を手放す。
    Release(usize),
    /// 前の物に後の物を結び付ける。
    Bind(usize, usize),
    /// 最後に結び付けた物を外す。
    Unbind(usize),
    /// 前の物が内に持つ相手に、後の物を足す。
    Keep(usize, usize),
    /// 前の物が内に持つ相手を、後の物だけにする。
    Exchange(usize, usize),
}

fn act() -> impl Strategy<Value = Act> {
    let at = any::<usize>;
    prop_oneof![
        3 => (vec(at(), 0..3), vec(at(), 0..3)).prop_map(|(parents, held)| Act::Make(parents, held)),
        2 => at().prop_map(Act::Retain),
        5 => at().prop_map(Act::Release),
        2 => (at(), at()).prop_map(|(to, what)| Act::Bind(to, what)),
        1 => at().prop_map(Act::Unbind),
        1 => (at(), at()).prop_map(|(to, what)| Act::Keep(to, what)),
        1 => (at(), at()).prop_map(|(to, what)| Act::Exchange(to, what)),
    ]
}

/// 模型と、ゲストの持つ参照。
#[derive(Debug, Default)]
struct World {
    objects: Objects<Thing>,
    /// ゲストの持つ参照の数。
    guest: BTreeMap<Id, u32>,
    /// 名前ごとの、見せた番地。
    shown: BTreeMap<u32, Vec<u32>>,
    /// 消えた名前。
    gone: BTreeSet<u32>,
    /// 返した番地。
    freed: BTreeSet<u32>,
}

/// 並び `all` の `at` 番目 (長さで割った余り)。空なら `None`。
fn choose<T: Copy>(all: &[T], at: usize) -> Option<T> {
    at.checked_rem(all.len()).and_then(|at| all.get(at)).copied()
}

impl World {
    /// 見せる参照を新しく取れる物。見せていない物は、持ち主が全て残っているときだけ。
    fn usable(&self, id: Id) -> bool {
        self.objects.get(id).is_some_and(|object| object.visible() || object.parents().iter().all(|parent| self.usable(*parent)))
    }

    fn live(&self) -> Vec<Id> {
        self.objects.all.keys().copied().filter(|id| self.usable(*id)).collect()
    }

    fn give(&mut self, id: Id) {
        let count = self.guest.entry(id).or_default();
        *count = count.saturating_add(1);
    }

    /// 消えたものを受け取る。区画も物も、一度だけ返る。
    fn clean(&mut self, cleanup: Cleanup<Thing>) -> Result<(), TestCaseError> {
        for remains in cleanup.into_order() {
            match remains {
                Remains::Faces(faces) => for addr in faces {
                    prop_assert!(self.freed.insert(addr), "区画 {addr} を二度返す");
                    prop_assert_eq!(self.objects.id(addr), None);
                },
                Remains::Gone { kind, .. } => {
                    prop_assert!(self.shown.get(&kind.name).into_iter().flatten().all(|addr| self.freed.contains(addr)), "区画より先に物を片付ける");
                    prop_assert!(self.gone.insert(kind.name), "{} が二度消える", kind.name);
                }
            }
        }
        Ok(())
    }

    fn perform(&mut self, act: &Act) -> Result<(), TestCaseError> {
        let live = self.live();
        match act {
            Act::Make(parents, held) => {
                let some = |list: &[usize]| list.iter().filter_map(|at| choose(&live, *at)).collect::<Vec<_>>();
                let name = u32::try_from(self.shown.len()).expect("小さな数");
                let id = self.objects.place(Thing { name, bound: Vec::new() }, some(parents), some(held)).expect("在る相手");
                prop_assert_eq!(self.objects.retain(id), Ok(1));
                self.give(id);
                let addrs = [Face::Main, Face::Unknown].map(|face| (face, name.saturating_mul(2).saturating_add(u32::from(face == Face::Unknown))));
                for (face, addr) in addrs {
                    self.objects.show(id, face, addr).expect("在る物");
                    prop_assert_eq!((self.objects.id(addr), self.objects.get(id).and_then(|object| object.shown(face))), (Some(id), Some(addr)));
                }
                self.shown.insert(name, addrs.map(|(_, addr)| addr).to_vec());
            }
            Act::Retain(at) => if let Some(id) = choose(&live, *at) {
                self.objects.retain(id).expect("在る物");
                self.give(id);
            },
            Act::Release(at) => {
                let owned: Vec<Id> = self.guest.iter().filter(|(_, count)| **count != 0).map(|(id, _)| *id).collect();
                if let Some(id) = choose(&owned, *at) {
                    let before = self.objects.get(id).map(|object| object.refs);
                    let (left, cleanup) = self.objects.release(id).expect("在る物");
                    prop_assert_eq!(before, left.checked_add(1));
                    let count = self.guest.get_mut(&id).expect("持っている物");
                    *count = count.saturating_sub(1);
                    self.clean(cleanup)?;
                }
            }
            Act::Bind(to, what) => if let (Some(to), Some(what)) = (choose(&live, *to), choose(&live, *what)) {
                self.objects.hold(what).expect("在る物");
                self.objects.get_mut(to).expect("在る物").kind.bound.push(what);
            },
            Act::Unbind(from) => if let Some(old) = choose(&live, *from).and_then(|from| self.objects.get_mut(from)?.kind.bound.pop()) {
                let cleanup = self.objects.let_go(old).expect("結び付けた物");
                self.clean(cleanup)?;
            },
            Act::Keep(to, what) => if let (Some(to), Some(what)) = (choose(&live, *to), choose(&live, *what)) {
                self.objects.keep(to, what).expect("在る物");
                prop_assert_eq!(self.objects.get(to).and_then(|object| object.held().last()), Some(&what));
            },
            Act::Exchange(to, what) => if let (Some(to), Some(what)) = (choose(&live, *to), choose(&live, *what)) {
                let cleanup = self.objects.exchange(to, what).expect("在る物");
                if let Some(object) = self.objects.get(to) {
                    prop_assert_eq!(object.held(), &[what][..]);
                }
                self.clean(cleanup)?;
            },
        }
        Ok(())
    }

    /// 見せる参照はゲストと見せる物の持ち主の数、内の参照は持つ物の数。どちらも無い物は残らない。
    fn counted(&self) -> Result<(), TestCaseError> {
        let mut refs = self.guest.clone();
        let mut holds: BTreeMap<Id, u32> = BTreeMap::new();
        for id in self.objects.all.keys().copied() {
            let object = self.objects.get(id).expect("在る物");
            for parent in object.parents().iter().filter(|_| object.visible()) {
                let count = refs.entry(*parent).or_default();
                *count = count.saturating_add(1);
            }
            for held in object.held().iter().chain(&object.kind.bound) {
                let count = holds.entry(*held).or_default();
                *count = count.saturating_add(1);
            }
        }
        for id in self.objects.all.keys().copied() {
            let object = self.objects.get(id).expect("在る物");
            let expected = [&refs, &holds].map(|counts| counts.get(&id).copied().unwrap_or(0));
            prop_assert_eq!([object.refs, object.holds], expected);
            prop_assert!(expected != [0; 2], "誰も持たない物が残る");
        }
        // 持たれている物は、表にある。
        for (id, count) in refs.iter().chain(&holds) {
            prop_assert!(*count == 0 || self.objects.get(*id).is_some());
        }
        let names: BTreeSet<u32> = self.objects.all.keys().copied().filter_map(|id| self.objects.get(id)).map(|object| object.kind.name).collect();
        prop_assert!(names.is_disjoint(&self.gone));
        prop_assert_eq!(names.len().saturating_add(self.gone.len()), self.shown.len());
        Ok(())
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// どの順で作り、結び付け、手放しても、数は持つ者の数で、持つ者の無い物は一度だけ消える。
    #[test]
    fn every_reference_has_a_holder(acts in vec(act(), 1..40)) {
        let mut world = World::default();
        for act in &acts {
            world.perform(act)?;
            world.counted()?;
        }
    }
}

/// 参照の無い新しい物を置く。
fn thing(objects: &mut Objects<Thing>, name: u32, parents: Vec<Id>, held: Vec<Id>) -> Id {
    let id = objects.place(Thing { name, bound: Vec::new() }, parents, held).expect("在る相手");
    objects.show(id, Face::Main, name).expect("在る物");
    id
}

/// 選ぶ物が幾つもあれば先に作った方で、無ければ何も返さない。
#[test]
fn the_first_picked_object_is_found() {
    let mut objects = Objects::default();
    let [first, second, third] = [1, 2, 3].map(|name| thing(&mut objects, name, Vec::new(), Vec::new()));
    assert_eq!([0, 1, 2, 3].map(|least| objects.find(|object| object.kind.name > least)), [Some(first), Some(second), Some(third), None]);
}

/// 消えた物の並びを、区画の番地 (`Err`) と、名前と持つ相手が残ったか (`Ok`) で並べる。
fn listed(cleanup: Cleanup<Thing>) -> Vec<Result<(u32, bool), Vec<u32>>> {
    cleanup
        .into_order()
        .into_iter()
        .map(|remains| match remains {
            Remains::Faces(faces) => Err(faces),
            Remains::Gone { kind, outlived, .. } => Ok((kind.name, outlived)),
        })
        .collect()
}

/// 消える物は、区画、持っていた物、自分の順に片付き、その後で持ち主の参照が返る。
#[test]
fn the_held_go_before_the_holder_and_the_owner_last() {
    let mut objects = Objects::default();
    let context = thing(&mut objects, 1, Vec::new(), Vec::new());
    let device = thing(&mut objects, 2, Vec::new(), vec![context]);
    let buffer = thing(&mut objects, 3, vec![device], Vec::new());
    let chain = thing(&mut objects, 4, vec![device], vec![buffer]);
    assert_eq!(objects.retain(chain), Ok(1));
    assert_eq!(objects.above(buffer, |kind| kind.name == 2), Some(device));
    assert_eq!(objects.above(chain, |kind| kind.name == 3), None);
    let mut bound = objects.clone();
    let (left, cleanup) = objects.release(chain).expect("在る物");
    assert_eq!(left, 0);
    assert_eq!(listed(cleanup), [Err(vec![4]), Err(vec![3]), Ok((3, false)), Ok((4, false)), Err(vec![2]), Err(vec![1]), Ok((1, false)), Ok((2, false))]);
    assert_eq!(objects.all.len(), 0);
    // 文脈に結び付いた裏の面は、鎖が消えても残ったと知らせる。装置と共に文脈が消えると、面も消える。
    bound.hold(buffer).expect("在る物");
    bound.get_mut(context).expect("在る物").kind.bound.push(buffer);
    let (_, cleanup) = bound.release(chain).expect("在る物");
    assert_eq!(listed(cleanup), [Err(vec![4]), Ok((4, true)), Err(vec![2]), Err(vec![1]), Err(vec![3]), Ok((3, false)), Ok((1, false)), Ok((2, false))]);
}

/// 無い物と、持っていない内の参照と、あふれる数は拒む。
#[test]
fn bad_counts_are_refused() {
    let mut objects = Objects::default();
    let one = thing(&mut objects, 1, Vec::new(), Vec::new());
    let two = thing(&mut objects, 2, Vec::new(), Vec::new());
    assert_eq!(objects.let_go(one), Err(Refused::NotHeld));
    objects.retain(one).expect("在る物");
    objects.get_mut(two).expect("在る物").refs = u32::MAX;
    objects.get_mut(two).expect("在る物").holds = u32::MAX;
    let before = objects.clone();
    assert_eq!(objects.retain(two), Err(Refused::Full));
    assert_eq!([objects.hold(two), objects.keep(one, two)], [Err(Refused::Full); 2]);
    assert_eq!(objects.exchange(one, two), Err(Refused::Full));
    assert_eq!(objects, before);
    assert!(objects.release(one).is_ok_and(|(left, _)| left == 0));
    let before = objects.clone();
    assert_eq!([objects.hold(one), objects.keep(one, two), objects.show(one, Face::Main, 9)], [Err(Refused::Missing); 3]);
    assert_eq!((objects.retain(one), objects.release(one).map(|(left, _)| left)), (Err(Refused::Missing), Err(Refused::Missing)));
    assert_eq!((objects.exchange(one, two), objects.let_go(one)), (Err(Refused::Missing), Err(Refused::Missing)));
    assert_eq!(objects.place(Thing::default(), Vec::new(), vec![one]), Err(Refused::Missing));
    assert_eq!(objects, before);
    objects.next = u32::MAX;
    assert_eq!(objects.place(Thing::default(), Vec::new(), Vec::new()), Err(Refused::Full));
}

/// 手放しと取り戻しは、全ての物が受けられるときだけ行う。
#[test]
fn resources_are_offered_together() {
    let mut objects = Objects::default();
    let [one, two, three] = [1, 2, 3].map(|name| thing(&mut objects, name, Vec::new(), Vec::new()));
    let offered = |objects: &Objects<Thing>| [one, two, three].map(|id| objects.get(id).map(|object| object.offered));
    assert_eq!((objects.offer(&[one, two], true), offered(&objects)), (Ok(true), [Some(true), Some(true), Some(false)]));
    assert_eq!((objects.offer(&[three, two], true), offered(&objects)), (Ok(false), [Some(true), Some(true), Some(false)]));
    assert_eq!((objects.offer(&[two, three], true), offered(&objects)), (Ok(false), [Some(true), Some(true), Some(false)]));
    assert_eq!((objects.offer(&[one, three], false), offered(&objects)), (Ok(false), [Some(true), Some(true), Some(false)]));
    assert_eq!((objects.offer(&[one], false), offered(&objects)), (Ok(true), [Some(false), Some(true), Some(false)]));
    objects.retain(one).expect("在る物");
    assert!(objects.release(one).is_ok_and(|(left, _)| left == 0));
    assert_eq!((objects.offer(&[two, one], false), objects.get(two).map(|object| object.offered)), (Err(Refused::Missing), Some(true)));
}

proptest! {
    #[test]
    fn the_first_ancestor_above_is_picked(depth in 1u32..6, wanted in 0u32..6) {
        let mut objects: Objects<Thing> = Objects::default();
        let mut chain = Vec::new();
        for name in 0..depth {
            let parents = chain.last().copied().into_iter().collect();
            chain.push(thing(&mut objects, name, parents, Vec::new()));
        }
        let last = chain.last().copied().expect("一つはある");
        let found = objects.above(last, |thing| thing.name == wanted);
        prop_assert_eq!(found, chain.get(usize::try_from(wanted).expect("小さい")).copied());
    }

    #[test]
    fn an_offer_changes_all_or_nothing(first in any::<bool>(), second in any::<bool>(), offered in any::<bool>()) {
        let mut objects: Objects<Thing> = Objects::default();
        let ids = [thing(&mut objects, 0, Vec::new(), Vec::new()), thing(&mut objects, 1, Vec::new(), Vec::new())];
        for (id, state) in ids.iter().zip([first, second]) {
            if state {
                objects.offer(&[*id], true).expect("ある");
            }
        }
        let before = ids.map(|id| objects.get(id).map(|object| object.offered));
        let changed = objects.offer(&ids, offered).expect("ある");
        let after = ids.map(|id| objects.get(id).map(|object| object.offered));
        prop_assert_eq!(changed, first != offered && second != offered);
        prop_assert_eq!(after, if changed { [Some(offered); 2] } else { before });
    }
}
