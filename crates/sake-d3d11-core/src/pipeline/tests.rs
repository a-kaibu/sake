//! 口の結び付けの性質。乱数の呼び出しの列を当てて、一回ごとに、数を足し引きして動く模型と同じ口になること、数え落としが無ければ
//! 書く口と他の口が同じ番を見ないこと、参照の数が合うことを確かめる。

use super::{Change, Exchange, Fit, Pipeline, Placed, STREAMS, Seen, Slot, TARGETS, Targets, Unseen, VIEWS, WHOLE, fit, fits};
use crate::describe::{buffer, linear, plane};
use crate::dxbc::Stage;
use crate::resource::Resource;
use crate::view::{Role, View, check};
use proptest::collection::vec;
use proptest::prelude::{Just, ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, prop_oneof, proptest};
use proptest::test_runner::TestCaseError;
use sake_ordered::{BTreeMap, BTreeSet};

/// 資源の番号の先頭。見え方の番号と重ならない。
const RESOURCES: u32 = 1000;

/// 作れる見え方の集まり。資源は、色の配列が二つと、深さの配列が一つ。
struct World {
    resources: Vec<Resource<()>>,
    views: BTreeMap<u32, View<u32>>,
}

impl World {
    fn new() -> World {
        let made = |format: u32, bind: u32| plane([16, 8, 2, 3, format, 1, 0, 0, bind, 0, 0]).expect("受ける説明");
        let resources = vec![made(28, 0xA8), made(28, 0xA8), made(39, 0x48)];
        let mut views = BTreeMap::new();
        for (at, resource) in (0u32..).zip(&resources) {
            for (role, number) in [(Role::Shader, 5u32), (Role::Target, 5), (Role::Unordered, 5), (Role::Depth, 4)] {
                for (mip, slice, count) in (0..2).flat_map(|mip| [(mip, 0, 1), (mip, 1, 1), (mip, 2, 1), (mip, 0, 2), (mip, 0, 3)]) {
                    let format = if at != 2 { 28 } else if role == Role::Depth { 40 } else { 41 };
                    let desc = match role {
                        Role::Shader => [format, number, mip, 1, slice, count],
                        // 深さの説明は、旗が次元の後に入る。
                        Role::Depth => [format, number, 0, mip, slice, count],
                        Role::Target | Role::Unordered => [format, number, mip, slice, count, 0],
                    };
                    if let Ok(view) = check(role, RESOURCES.saturating_add(at), resource, Some(desc)) {
                        views.insert(u32::try_from(views.len()).expect("小さな数"), view);
                    }
                }
            }
        }
        World { resources, views }
    }

    /// 種類 `role` の見え方の一つ。
    fn pick(&self, role: Role, at: Option<usize>) -> Option<Seen<u32>> {
        let all: Vec<_> = self.views.iter().filter(|(_, view)| view.role == role).collect();
        at.map(|at| all[at.checked_rem(all.len()).expect("見え方がある")]).map(|(id, view)| (*id, *view))
    }

    /// 口に付いた番号の見え方。
    fn view(&self, id: u32) -> &View<u32> {
        self.views.get(&id).expect("作った見え方")
    }

    fn resource(&self, view: &View<u32>) -> &Resource<()> {
        &self.resources[usize::try_from(view.resource.saturating_sub(RESOURCES)).expect("小さな数")]
    }
}

/// 見える番を一つずつ並べたもの。
fn parts(view: &View<u32>) -> BTreeSet<(u32, u32, u32)> {
    let ((mip, mips), (slice, slices)) = (view.range.mips, view.range.slices);
    (0..mips).flat_map(|level| (0..slices).map(move |of| (view.resource, mip.saturating_add(level), slice.saturating_add(of)))).collect()
}

/// 一つの呼び出し。数は見え方の表の番号で、`None` は NULL。
#[derive(Clone, Debug)]
enum Call {
    /// 描く先と深さ (`None` は残す) と、順番の無い見え方 (`None` は残す)。
    Output(Option<(Vec<Option<usize>>, Option<usize>)>, Option<(u32, Vec<Option<usize>>)>),
    /// 計算の段の、順番の無い見え方。
    Compute(u32, Vec<Option<usize>>),
    /// シェーダの資源。
    Read(Stage, u32, Option<usize>),
    /// 頂点のバッファ。
    Vertex(u32, Option<u32>),
    /// 番号のバッファ。
    Index(Option<u32>),
    /// 流し出す先。
    Stream(Vec<Option<u32>>),
    /// 全ての口を空にする。
    Clear,
}

/// 見え方を `at` から選ぶ呼び出し。
fn call(at: impl Strategy<Value = usize> + Clone) -> impl Strategy<Value = Call> {
    let view = move || proptest::option::weighted(0.7, at.clone());
    // バッファの番号は、見え方と資源の番号と重ならない。
    let buffer = || proptest::option::weighted(0.7, 2000u32..2004);
    let drawn = (vec(view(), 0..4), view());
    let views = (0u32..5, vec(view(), 0..3));
    prop_oneof![
        3 => (proptest::option::weighted(0.8, drawn), proptest::option::weighted(0.4, views.clone())).prop_map(|(drawn, views)| Call::Output(drawn, views)),
        2 => views.prop_map(|(start, views)| Call::Compute(start, views)),
        4 => (prop_oneof![Just(Stage::Pixel), Just(Stage::Compute)], 0u32..4, view()).prop_map(|(stage, slot, view)| Call::Read(stage, slot, view)),
        1 => (0u32..3, buffer()).prop_map(|(slot, buffer)| Call::Vertex(slot, buffer)),
        1 => buffer().prop_map(Call::Index),
        1 => vec(buffer(), 0..5).prop_map(Call::Stream),
        1 => Just(Call::Clear),
    ]
}

/// 書く口か。
fn writes(slot: Slot) -> bool {
    matches!(slot, Slot::Target(_) | Slot::Depth | Slot::OutputView(_) | Slot::ComputeView(_))
}

/// 実機の動きの模型: 口に入れるたびと空にするたびに、資源ごとの書く口の数を足し引きする。
#[derive(Default)]
struct Machine {
    slots: BTreeMap<Slot, u32>,
    counts: BTreeMap<u32, i64>,
}

impl Machine {
    fn add(&mut self, view: &View<u32>, step: i64) {
        let count = self.counts.entry(view.resource).or_default();
        *count = count.saturating_add(step);
    }

    fn checked(&self, view: &View<u32>) -> bool {
        self.counts.get(&view.resource).is_some_and(|count| *count != 0)
    }

    fn put(&mut self, world: &World, slot: Slot, new: Option<u32>) {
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
    fn bind(&mut self, world: &World, plan: &[(Slot, Option<Seen<u32>>)], mends: bool) {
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

    fn output(&mut self, world: &World, drawn: Option<&Targets<u32>>, views: Option<&Vec<(u32, Option<Seen<u32>>)>>) {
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
fn settle(pipeline: &mut Pipeline<u32>, counts: &mut BTreeMap<u32, u32>, placed: Result<Placed<u32>, Unseen>) {
    match placed.expect("書く口は見え方") {
        Placed::Changes(changes) => perform(pipeline, counts, changes),
        Placed::Refused(lost) => pipeline.lose(lost),
    }
}

/// 口の替え方を順に行い、内の参照を数える。
fn perform(pipeline: &mut Pipeline<u32>, counts: &mut BTreeMap<u32, u32>, changes: Vec<Change<u32>>) {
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
fn sound(world: &World, pipeline: &Pipeline<u32>, counts: &BTreeMap<u32, u32>) -> Result<(), TestCaseError> {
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
fn follow(calls: Vec<Call>) -> Result<(), TestCaseError> {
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
                perform(&mut pipeline, &mut counts, vec![(Slot::Resource(stage, slot), new.map(|(id, _)| id))]);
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
                perform(&mut pipeline, &mut counts, vec![(Slot::Vertex(slot), new)]);
            }
            Call::Index(buffer) => {
                pipeline.index = [42, 4];
                let new = buffer.filter(|id| !pipeline.streamed(*id));
                perform(&mut pipeline, &mut counts, vec![(Slot::Index, new)]);
            }
            Call::Stream(mut list) => {
                // 同じバッファを二度渡す呼び出しは、結び付ける前に無視される。
                let mut known = BTreeSet::new();
                list.retain(|id| id.is_none_or(|id| known.insert(id)));
                let changes = pipeline.stream(&list);
                perform(&mut pipeline, &mut counts, changes);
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

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// どの呼び出しの列でも、口は模型と同じで、参照の数は口の数と同じ。数え落としが無ければ、書く口の見る番を他の口は見ない。
    #[test]
    fn slots_follow_the_counts(calls in vec(call(0usize..60), 1..16)) {
        follow(calls)?;
    }

    /// 互いに重なりやすい少しの見え方だけの列でも同じ (断られて数え落とした後の動きが多く出る)。
    #[test]
    fn crowded_slots_follow_the_counts(calls in vec(call(prop_oneof![4 => 0usize..4, 1 => Just(10)]), 8..32)) {
        follow(calls)?;
    }

    /// 範囲は、16 個ずつの組の数で、4096 個までのときだけ受ける。
    #[test]
    fn ranges_come_in_sixteens(first in any::<u32>(), count in prop_oneof![0u32..5000, any::<u32>()], aligned in any::<bool>()) {
        let [first, count] = if aligned { [first & !15, count & !15] } else { [first, count] };
        prop_assert_eq!(fits([first, count]), first.trailing_zeros() >= 4 && count.trailing_zeros() >= 4 && count <= WHOLE);
    }
}

/// 断った計算の段の呼び出しは、付いていた口の数を数え落とす。その数の口が付いた資源は調べないので、重なりが残る (実機で縮めた列)。
#[test]
fn a_refused_call_hides_the_slots() {
    let world = World::new();
    let seen = |id: u32| world.views.get(&id);
    // 見え方は、資源ごとに (枚, 数) の五組が二段。0 番と 10 番は、違う資源の同じ番。
    let view = |at: usize| world.pick(Role::Unordered, Some(at));
    let id = |at: usize| view(at).map(|(id, _)| id);
    let (mut pipeline, mut counts) = (Pipeline::default(), BTreeMap::new());
    let mut compute = |pipeline: &mut Pipeline<u32>, slots: [(u32, Option<Seen<u32>>); 2]| {
        let placed = pipeline.compute(seen, slots.to_vec());
        settle(pipeline, &mut counts, placed);
    };
    compute(&mut pipeline, [(2, view(0)), (3, view(5))]);
    let bound = pipeline.bound.clone();
    compute(&mut pipeline, [(2, view(10)), (3, view(10))]);
    assert_eq!(pipeline.bound, bound);
    assert_eq!(pipeline.lost, BTreeMap::from([(RESOURCES, 2)]));
    // 口を空にしても直らない。付いた数が数え落とした数と違う間は調べるので二つ目を断り、同じになれば通す。
    let mut empty = pipeline.clone();
    assert_eq!(empty.clear().len(), 2);
    let twice = || vec![(0, view(0)), (1, view(0))];
    assert_eq!(empty.compute(seen, twice()), Ok(Placed::Refused(Vec::new())));
    let mut nearer = Pipeline { lost: BTreeMap::from([(RESOURCES, 1)]), ..Pipeline::default() };
    assert_eq!(nearer.compute(seen, twice()), Ok(Placed::Changes(vec![(Slot::ComputeView(0), id(0)), (Slot::ComputeView(1), id(0))])));
    nearer.lose(vec![RESOURCES]);
    assert_eq!(nearer.lost, pipeline.lost);
    // 5 番は調べずに二つの口に残る。3 番は、0 番と重なるので、入った 5 番の後で調べて外す。
    let placed = pipeline.output(seen, None, Some(vec![(2, view(5)), (3, view(3))]));
    settle(&mut pipeline, &mut BTreeMap::from([(id(0).expect("ある"), 1), (id(5).expect("ある"), 1)]), placed);
    assert_eq!([Slot::ComputeView(2), Slot::ComputeView(3), Slot::OutputView(2), Slot::OutputView(3)].map(|slot| pipeline.at(slot)), [None, id(5), id(5), id(3)]);
}

/// 描く先と順番の無い見え方は、口の番号を分け合う。
#[test]
fn targets_and_views_share_the_numbers() {
    let world = World::new();
    let seen = |id: u32| world.views.get(&id);
    let target = |at: usize| world.pick(Role::Target, Some(at));
    let view = |at: usize| world.pick(Role::Unordered, Some(at));
    let drawn = |slots: Vec<Option<Seen<u32>>>| Some(Targets { count: u32::try_from(slots.len()).expect("小さな数"), slots, depth: None });
    let (mut pipeline, mut counts) = (Pipeline::default(), BTreeMap::new());
    let mut output = |pipeline: &mut Pipeline<u32>, drawn, views| {
        let placed = pipeline.output(seen, drawn, views);
        settle(pipeline, &mut counts, placed);
    };
    output(&mut pipeline, drawn(vec![target(0), target(1), target(2)]), None);
    assert!(pipeline.several_outputs());
    output(&mut pipeline, None, Some(vec![(1, view(10))]));
    assert_eq!(pipeline.bound, BTreeMap::from([(Slot::Target(0), target(0).expect("ある").0), (Slot::OutputView(1), view(10).expect("ある").0)]));
    assert!(pipeline.several_outputs());
    // 描く先が 1 番に届かなければ、見え方は残る。
    output(&mut pipeline, drawn(vec![target(1)]), None);
    assert!(pipeline.at(Slot::OutputView(1)).is_some());
    output(&mut pipeline, drawn(vec![target(1), target(2)]), None);
    assert_eq!(pipeline.at(Slot::OutputView(1)), None);
    output(&mut pipeline, drawn(vec![target(1)]), None);
    assert!(!pipeline.several_outputs());
}

/// 見え方の無い番号が書く口にあれば、黙って進めない。
#[test]
fn a_written_slot_needs_a_view() {
    let world = World::new();
    let view = world.pick(Role::Unordered, Some(0));
    let mut pipeline = Pipeline::default();
    perform(&mut pipeline, &mut BTreeMap::new(), vec![(Slot::Depth, Some(1))]);
    assert_eq!(pipeline.output(|_| None, None, Some(vec![(1, view)])), Err(Unseen));
    assert_eq!(pipeline.compute(|_| None, vec![(1, view)]), Err(Unseen));
    assert_eq!(pipeline.readable(|_| None, &view.expect("ある").1), Err(Unseen));
}

/// 作ったばかりの文脈は、何も結び付けず、混ぜる係数は 1、標本は全て。
#[test]
fn a_new_context_is_empty() {
    let new = Pipeline::<u32>::default();
    assert_eq!((new.all(), new.factor, new.mask, new.reference), (Vec::new(), [1.0f32.to_bits(); 4], u32::MAX, 0));
}

/// 一緒に結び付けられない理由は、寸法と枚と標本の数、書くのを止めた深さの順に調べる。
#[test]
fn the_first_mismatch_is_the_reason() {
    let made = |size: [u32; 2], array: u32, samples: u32| plane([size[0], size[1], 1, array, 28, samples, 0, 0, 0x28, 0, 0]).expect("受ける説明");
    let whole = |resource: &Resource<()>, id: u32| check(Role::Target, id, resource, None).expect("受ける見え方");
    let base = made([16, 8], 2, 1);
    let of = |other: &Resource<()>, id: u32| fit(&[(whole(&base, 1), &base), (whole(other, id), other)]);
    assert_eq!(of(&base, 2), Some(Fit::Together));
    assert_eq!(of(&base, 1), Some(Fit::Together));
    assert_eq!(of(&made([16, 4], 2, 4), 1), Some(Fit::Differ));
    assert_eq!(of(&made([8, 8], 2, 1), 2), Some(Fit::Differ));
    assert_eq!([of(&made([16, 8], 3, 1), 1), of(&made([16, 8], 2, 4), 2)], [Some(Fit::Differ); 2]);
    let line = linear([16, 1, 2, 28, 0, 0x28, 0, 0]).expect("受ける説明");
    assert_eq!(of(&line, 2), Some(Fit::Differ));
    // 高さが 1 の 2D と 1D は、寸法が同じでも次元が違う。
    let flat = made([16, 1], 2, 1);
    assert_eq!(fit(&[(whole(&flat, 1), &flat), (whole(&line, 2), &line)]), Some(Fit::Differ));
    // 大きさは、見える段のもの。
    let mips = plane([32, 16, 2, 2, 28, 1, 0, 0, 0x28, 0, 0]).expect("受ける説明");
    let small = |mip| check(Role::Target, 2, &mips, Some([28, 5, mip, 0, 2, 0])).expect("受ける見え方");
    assert_eq!([0, 1].map(|mip| fit(&[(whole(&base, 1), &base), (small(mip), &mips)])), [Some(Fit::Differ), Some(Fit::Together)]);
    // バッファの幅は、バッファの大きさでなく、見える要素の数。
    let bytes = buffer([64, 0, 0x20, 0, 0, 0]).expect("受ける説明");
    let elements = |id, first, count| (check(Role::Target, id, &bytes, Some([28, 1, first, count, 0, 0])).expect("受ける見え方"), &bytes);
    assert_eq!(fit(&[elements(1, 0, 4), elements(2, 4, 8)]), Some(Fit::Differ));
    assert_eq!(fit(&[elements(1, 0, 4), elements(2, 4, 4)]), Some(Fit::Together));
    let depth = plane([16, 8, 1, 2, 45, 1, 0, 0, 0x40, 0, 0]).expect("受ける説明");
    // 旗 1 は深さを書かない (D3D11_DSV_READ_ONLY_DEPTH)。
    let kept = check(Role::Depth, 3, &depth, Some([45, 4, 1, 0, 0, 2])).expect("受ける見え方");
    assert_eq!(fit(&[(whole(&base, 1), &base), (kept, &depth), (whole(&base, 1), &base)]), Some(Fit::ReadOnly));
    assert_eq!(fit::<u32, ()>(&[]), Some(Fit::Together));
}

proptest! {
    #[test]
    fn several_outputs_need_a_second_target_or_a_view(at in 0usize..4, id in 1u32..9) {
        let mut pipeline: Pipeline<u32> = Pipeline::default();
        let slot = [Slot::Target(0), Slot::Depth, Slot::Target(1), Slot::OutputView(0)][at];
        prop_assert!(!pipeline.several_outputs());
        let _exchange = pipeline.exchange(slot, Some(id));
        prop_assert_eq!(pipeline.several_outputs(), at >= 2);
    }
}

proptest! {
    #[test]
    fn swapping_keeps_what_belongs_to_the_context(mine in any::<u32>(), theirs in any::<u32>(), counted in any::<u32>(), topology in any::<u32>()) {
        let mut context = Pipeline::<u32> { topology, state: Some(mine), ..Pipeline::default() };
        context.counting.insert(counted);
        let mut stored = Pipeline::<u32> { state: Some(theirs), ..Pipeline::default() };
        context.swap_state(&mut stored);
        prop_assert_eq!((context.topology, context.state, context.counting.contains(&counted)), (0, Some(theirs), true));
        prop_assert_eq!((stored.topology, stored.state, stored.counting.len()), (topology, Some(mine), 0));
    }
}
