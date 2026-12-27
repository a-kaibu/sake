//! 手本と並べて進めるオブジェクトの世界。
use super::*;

/// ゲストのすること。番号は、できる相手の並びの中の位置 (並びの長さで割った余り)。
#[derive(Clone, Debug)]
pub(super) enum Act {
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

pub(super) fn act() -> impl Strategy<Value = Act> {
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
pub(super) struct World {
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
pub(super) fn choose<T: Copy>(all: &[T], at: usize) -> Option<T> {
    at.checked_rem(all.len()).and_then(|at| all.get(at)).copied()
}

impl World {
    /// 見せる参照を新しく取れる物。見せていない物は、持ち主が全て残っているときだけ。
    pub(super) fn usable(&self, id: Id) -> bool {
        self.objects.get(id).is_some_and(|object| object.visible() || object.parents().iter().all(|parent| self.usable(*parent)))
    }

    pub(super) fn live(&self) -> Vec<Id> {
        self.objects.all.keys().copied().filter(|id| self.usable(*id)).collect()
    }

    pub(super) fn give(&mut self, id: Id) {
        let count = self.guest.entry(id).or_default();
        *count = count.saturating_add(1);
    }

    /// 消えたものを受け取る。区画も物も、一度だけ返る。
    pub(super) fn clean(&mut self, cleanup: Cleanup<Thing>) -> Result<(), TestCaseError> {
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

    pub(super) fn perform(&mut self, act: &Act) -> Result<(), TestCaseError> {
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
    pub(super) fn counted(&self) -> Result<(), TestCaseError> {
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
