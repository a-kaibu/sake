//! 口の結び付けを手本と並べて進める機械。
use crate::pipeline::Changed;
use super::*;

/// 実機の動きの模型: 口に入れるたびと空にするたびに、資源ごとの書く口の数を足し引きする。
#[derive(Default)]
pub(super) struct Machine {
    slots: BTreeMap<Slot, u32>,
    counts: BTreeMap<u32, i64>,
}

impl Machine {
    pub(super) fn add(&mut self, view: &View<u32>, step: i64) {
        let count = self.counts.entry(view.resource).or_default();
        *count = count.saturating_add(step);
    }

    pub(super) fn checked(&self, view: &View<u32>) -> bool {
        self.counts.get(&view.resource).is_some_and(|count| *count != 0)
    }

    pub(super) fn put(&mut self, world: &World, slot: Slot, new: Option<u32>) {
        let old = match new {
            Some(new) => self.slots.insert(slot, new),
            None => self.slots.remove(&slot),
        };
        for (id, step) in [(old, -1), (new, 1)] {
            if let Some(view) = id.and_then(|id| world.views.get(&id)).filter(|_| writes(slot)) {
                self.add(view, step);
            }
        }
    }

    /// 書く口の並びを入れる。`mends` は、断ったときに数を戻すか。
    pub(super) fn bind(&mut self, world: &World, plan: &[(Slot, Option<Seen<u32>>)], mends: bool) {
        let before = self.counts.clone();
        for (slot, _) in plan {
            if let Some(view) = self.slots.get(slot).map(|id| *world.view(*id)) {
                self.add(&view, -1);
            }
        }
        let given: Vec<View<u32>> = plan.iter().filter_map(|(_, given)| given.map(|(_, view)| view)).collect();
        for (at, view) in given.iter().enumerate() {
            if self.checked(view) && given[..at].iter().any(|other| !parts(other).is_disjoint(&parts(view))) {
                given[..at].iter().for_each(|view| self.add(view, -1));
                if mends {
                    self.counts = before;
                }
                return;
            }
            self.add(view, 1);
        }
        self.counts = before;
        for (slot, _) in plan {
            self.put(world, *slot, None);
        }
        let mut late = Vec::new();
        for (slot, given) in plan {
            let Some((id, view)) = given else { continue };
            let checked = self.checked(view);
            let meets = |other: &u32| world.views.get(other).is_some_and(|other| !parts(other).is_disjoint(&parts(view)));
            for (other, _) in self.slots.iter().filter(|(_, id)| meets(id)) {
                if matches!(other, Slot::Resource(..)) || (checked && plan.iter().all(|(slot, _)| slot != other)) {
                    late.push(*other);
                }
            }
            self.put(world, *slot, Some(*id));
        }
        for slot in late {
            self.put(world, slot, None);
        }
    }

    pub(super) fn output(&mut self, world: &World, drawn: Option<&Targets<u32>>, views: Option<&Vec<(u32, Option<Seen<u32>>)>>) {
        let first = views.and_then(|views| views.first()).map_or(VIEWS, |(slot, _)| *slot);
        let mut plan = Vec::new();
        for at in 0..TARGETS {
            let given = drawn.and_then(|drawn| *drawn.slots.get(usize::try_from(at).expect("小さな数"))?);
            if drawn.is_some() || at >= first {
                plan.push((Slot::Target(at), given.filter(|_| at < first)));
            }
        }
        plan.extend(drawn.map(|drawn| (Slot::Depth, drawn.depth)));
        for at in 0..VIEWS {
            let given = views.and_then(|views| views.iter().find(|(slot, _)| *slot == at)?.1);
            if views.is_some() || drawn.is_some_and(|drawn| at < drawn.count) {
                plan.push((Slot::OutputView(at), given));
            }
        }
        self.bind(world, &plan, true);
    }
}

/// 書く口を結び付けた答えを行う。
pub(super) fn settle(pipeline: &mut Pipeline<u32>, counts: &mut BTreeMap<u32, u32>, placed: Result<Placed<u32>, Unseen>) {
    match placed.expect("書く口は見え方") {
        Placed::Changes(changes) => perform(pipeline, counts, changes),
        Placed::Refused(lost) => pipeline.lose(lost),
    }
}

/// 口の替え方を順に行い、内の参照を数える。
pub(super) fn perform(pipeline: &mut Pipeline<u32>, counts: &mut BTreeMap<u32, u32>, changes: Changed<u32>) {
    for (slot, new) in changes {
        let Exchange { held, released } = pipeline.exchange(slot, new);
        assert!(held.is_none() || held != released);
        if let Some(held) = held {
            let count = counts.entry(held).or_default();
            *count = count.saturating_add(1);
        }
        if let Some(released) = released {
            let count = counts.get_mut(&released).expect("持っている物");
            *count = count.checked_sub(1).expect("数えた参照");
        }
    }
}

/// どの時も成り立つこと。
pub(super) fn sound(world: &World, pipeline: &Pipeline<u32>, counts: &BTreeMap<u32, u32>) -> Result<(), TestCaseError> {
    let mut held: BTreeMap<u32, u32> = BTreeMap::new();
    for id in pipeline.all() {
        let count = held.entry(id).or_default();
        *count = count.saturating_add(1);
    }
    prop_assert_eq!(held, counts.iter().filter(|(_, count)| **count != 0).map(|(id, count)| (*id, *count)).collect::<BTreeMap<_, _>>());
    if !pipeline.lost.is_empty() {
        return Ok(());
    }
    let bound: Vec<(Slot, u32)> = pipeline.bound.iter().map(|(slot, id)| (*slot, *id)).collect();
    for (at, (slot, id)) in bound.iter().enumerate() {
        for (other, with) in bound.iter().take(at) {
            let (one, two) = (world.views.get(id), world.views.get(with));
            if let (Some(one), Some(two)) = (one, two)
                && (writes(*slot) || writes(*other))
            {
                prop_assert!(parts(one).is_disjoint(&parts(two)), "{:?} と {:?} が同じ番を見る", slot, other);
            }
            let streams = [slot, other].map(|slot| matches!(slot, Slot::Stream(_)));
            prop_assert!(id != with || streams == [false; 2] || id < &2000, "{:?} と {:?} が同じバッファ", slot, other);
        }
    }
    Ok(())
}

/// 呼び出しの列を文脈と模型に当てて、一回ごとに比べる。
pub(super) fn follow(calls: Vec<Call>) -> Result<(), TestCaseError> {
    let world = World::new();
    let seen = |id: u32| world.views.get(&id);
    let (mut pipeline, mut counts, mut machine) = (Pipeline::default(), BTreeMap::new(), Machine::default());
    for call in calls {
        let before = pipeline.clone();
        match call {
            Call::Output(drawn, views) => {
                let drawn = drawn.map(|(slots, depth)| Targets {
                    count: u32::try_from(slots.len()).expect("小さな数"),
                    slots: slots.into_iter().map(|at| world.pick(Role::Target, at)).collect(),
                    depth: world.pick(Role::Depth, depth),
                });
                // 測っていない組は、結び付ける前に拒まれている。
                if let Some(Targets { slots, depth, .. }) = &drawn {
                    let given: Vec<_> = slots.iter().chain([depth]).flatten().map(|(_, view)| (*view, world.resource(view))).collect();
                    if fit(&given) != Some(Fit::Together) {
                        continue;
                    }
                }
                let views: Option<Vec<(u32, Option<Seen<u32>>)>> = views.map(|(start, views)| (start..).zip(views.into_iter().map(|at| world.pick(Role::Unordered, at))).collect());
                machine.output(&world, drawn.as_ref(), views.as_ref());
                let placed = pipeline.output(seen, drawn, views);
                settle(&mut pipeline, &mut counts, placed);
            }
            Call::Compute(start, views) => {
                let given: Vec<_> = (start..).zip(views.into_iter().map(|at| world.pick(Role::Unordered, at))).collect();
                machine.bind(&world, &given.iter().map(|(slot, given)| (Slot::ComputeView(*slot), *given)).collect::<Vec<_>>(), false);
                let placed = pipeline.compute(seen, given);
                settle(&mut pipeline, &mut counts, placed);
            }
            Call::Read(stage, slot, at) => {
                let given = world.pick(Role::Shader, at);
                let meets = |view: &View<u32>| machine.slots.iter().any(|(slot, id)| writes(*slot) && !parts(world.view(*id)).is_disjoint(&parts(view)));
                let expected = given.filter(|(_, view)| !(machine.checked(view) && meets(view)));
                machine.put(&world, Slot::Resource(stage, slot), expected.map(|(id, _)| id));
                let new = given.filter(|(_, view)| pipeline.readable(seen, view).expect("書く口は見え方"));
                perform(&mut pipeline, &mut counts, smallvec::smallvec![(Slot::Resource(stage, slot), new.map(|(id, _)| id))]);
            }
            Call::Clear => {
                machine.slots.keys().copied().collect::<Vec<_>>().into_iter().for_each(|slot| machine.put(&world, slot, None));
                for id in pipeline.clear() {
                    let count = counts.get_mut(&id).expect("持っている物");
                    *count = count.checked_sub(1).expect("数えた参照");
                }
                let lost = pipeline.lost.clone();
                let last = before.bound.keys().rev().find_map(|slot| if let Slot::Vertex(at) = slot { Some(*at) } else { None });
                let vertices = before.vertices.into_iter().filter(|(at, _)| last.is_none_or(|last| *at > last)).collect();
                prop_assert_eq!(&pipeline, &Pipeline { vertices, lost, ..Pipeline::default() });
            }
            Call::Vertex(slot, buffer) => {
                pipeline.vertices.insert(slot, [16, 4]);
                let new = buffer.filter(|id| !pipeline.streamed(*id));
                perform(&mut pipeline, &mut counts, smallvec::smallvec![(Slot::Vertex(slot), new)]);
            }
            Call::Index(buffer) => {
                pipeline.index = [42, 4];
                let new = buffer.filter(|id| !pipeline.streamed(*id));
                perform(&mut pipeline, &mut counts, smallvec::smallvec![(Slot::Index, new)]);
            }
            Call::Stream(mut list) => {
                // 同じバッファを二度渡す呼び出しは、結び付ける前に無視される。
                let mut known = BTreeSet::new();
                list.retain(|id| id.is_none_or(|id| known.insert(id)));
                let changes = pipeline.stream(&list);
                perform(&mut pipeline, &mut counts, changes.into_iter().collect());
                for (at, given) in (0..STREAMS).zip(list.iter().copied().chain(core::iter::repeat(None))) {
                    prop_assert_eq!(pipeline.at(Slot::Stream(at)), given);
                }
                // 空になった口だけが、語も 0 に戻る。
                let taken = |slot: Slot| before.at(slot).is_some_and(|id| list.contains(&Some(id)));
                prop_assert_eq!(pipeline.index, if taken(Slot::Index) { [0; 2] } else { before.index });
                let words: BTreeMap<_, _> = before.vertices.iter().filter(|(at, _)| !taken(Slot::Vertex(**at))).map(|(at, words)| (*at, *words)).collect();
                prop_assert_eq!(&pipeline.vertices, &words);
            }
        }
        let views = |slot: &Slot| writes(*slot) || matches!(slot, Slot::Resource(..));
        prop_assert_eq!(pipeline.bound.iter().filter(|(slot, _)| views(slot)).collect::<Vec<_>>(), machine.slots.iter().collect::<Vec<_>>());
        sound(&world, &pipeline, &counts)?;
    }
    // 資源を見る口は、その資源の見え方の口の全て。
    for resource in (RESOURCES..).take(3) {
        let expected: Vec<Slot> = pipeline.bound.iter().filter(|(_, id)| world.views.get(id).is_some_and(|view| view.resource == resource)).map(|(slot, _)| *slot).collect();
        prop_assert_eq!(pipeline.seeing(seen, resource), expected);
    }
    Ok(())
}
