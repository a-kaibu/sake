//! 口の結び付けの性質。乱数の呼び出しの列を当てて、一回ごとに、書く口と他の口が同じ番を見ないことと、参照の数が合うことを確かめる。

use super::{Change, Clash, Exchange, Fit, Pipeline, STREAMS, Seen, Slot, TARGETS, Targets, WHOLE, fit, fits};
use crate::describe::{buffer, linear, plane};
use crate::dxbc::Stage;
use crate::resource::Resource;
use crate::view::{Role, View, check};
use proptest::collection::vec;
use proptest::prelude::{Just, ProptestConfig, Strategy, any, prop_assert, prop_assert_eq, prop_oneof, proptest};
use proptest::test_runner::TestCaseError;
use std::collections::{BTreeMap, BTreeSet};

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
}

fn call() -> impl Strategy<Value = Call> {
    let view = || proptest::option::weighted(0.7, 0usize..60);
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
    ]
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
    let bound: Vec<(Slot, u32)> = pipeline.bound.iter().map(|(slot, id)| (*slot, *id)).collect();
    let writes = |slot: Slot| matches!(slot, Slot::Target(_) | Slot::Depth | Slot::OutputView(_) | Slot::ComputeView(_));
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

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// どの呼び出しの列でも、書く口の見る番を他の口は見ず、参照の数は口の数と同じ。渡した物は、重ならなければ渡した口に入る。
    #[test]
    fn written_parts_have_one_slot(calls in vec(call(), 1..12)) {
        let world = World::new();
        let seen = |id: u32| world.views.get(&id);
        let (mut pipeline, mut counts) = (Pipeline::default(), BTreeMap::new());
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
                    match pipeline.output(seen, drawn.clone(), views.clone()) {
                        Ok(changes) => {
                            let empty = changes.is_empty();
                            perform(&mut pipeline, &mut counts, changes);
                            if empty {
                                prop_assert_eq!(&pipeline, &before);
                            } else {
                                let first = views.iter().flatten().map(|(slot, _)| *slot).min().unwrap_or(u32::MAX);
                                if let Some(Targets { slots, depth, .. }) = drawn {
                                    for (at, given) in (0..TARGETS).zip(slots.into_iter().chain(core::iter::repeat(None))) {
                                        prop_assert_eq!(pipeline.at(Slot::Target(at)), given.filter(|_| at < first).map(|(id, _)| id));
                                    }
                                    prop_assert_eq!(pipeline.at(Slot::Depth), depth.map(|(id, _)| id));
                                }
                                if let Some(views) = views {
                                    let expected: BTreeMap<u32, u32> = views.into_iter().filter_map(|(slot, given)| Some((slot, given?.0))).collect();
                                    let found: BTreeMap<u32, u32> = (0..64).filter_map(|slot| Some((slot, pipeline.at(Slot::OutputView(slot))?))).collect();
                                    prop_assert_eq!(found, expected);
                                }
                            }
                        }
                        Err(clash) => prop_assert_eq!(clash, Clash::Shared),
                    }
                }
                Call::Compute(start, views) => {
                    let given: Vec<_> = (start..).zip(views.into_iter().map(|at| world.pick(Role::Unordered, at))).collect();
                    let changes = pipeline.compute(seen, given.clone());
                    let twice = given.iter().enumerate().any(|(at, (_, one))| given.iter().take(at).any(|(_, two)| one.zip(*two).is_some_and(|(one, two)| !parts(&one.1).is_disjoint(&parts(&two.1)))));
                    prop_assert!(changes.is_empty() == (twice || given.is_empty()));
                    perform(&mut pipeline, &mut counts, changes);
                    for (slot, given) in given.into_iter().filter(|_| !twice) {
                        prop_assert_eq!(pipeline.at(Slot::ComputeView(slot)), given.map(|(id, _)| id));
                    }
                }
                Call::Read(stage, slot, at) => {
                    let new = world.pick(Role::Shader, at).filter(|(_, view)| pipeline.readable(seen, view));
                    let written = core::iter::once(Slot::Depth).chain((0..64).flat_map(|at| [Slot::Target(at), Slot::OutputView(at), Slot::ComputeView(at)]));
                    let written: BTreeSet<_> = written.filter_map(|slot| world.views.get(&pipeline.at(slot)?)).flat_map(parts).collect();
                    prop_assert_eq!(new.is_some(), world.pick(Role::Shader, at).is_some_and(|(_, view)| parts(&view).is_disjoint(&written)));
                    perform(&mut pipeline, &mut counts, vec![(Slot::Resource(stage, slot), new.map(|(id, _)| id))]);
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
            sound(&world, &pipeline, &counts)?;
        }
        // 資源を見る口は、その資源の見え方の口の全て。
        for resource in (RESOURCES..).take(3) {
            let expected: Vec<Slot> = pipeline.bound.iter().filter(|(_, id)| world.views.get(id).is_some_and(|view| view.resource == resource)).map(|(slot, _)| *slot).collect();
            prop_assert_eq!(pipeline.seeing(seen, resource), expected);
        }
    }

    /// 範囲は、16 個ずつの組の数で、4096 個までのときだけ受ける。
    #[test]
    fn ranges_come_in_sixteens(first in any::<u32>(), count in prop_oneof![0u32..5000, any::<u32>()], aligned in any::<bool>()) {
        let [first, count] = if aligned { [first & !15, count & !15] } else { [first, count] };
        prop_assert_eq!(fits([first, count]), first.trailing_zeros() >= 4 && count.trailing_zeros() >= 4 && count <= WHOLE);
    }
}

/// 残す口と新しい口が、同じ番か同じ画素を使う組と、見え方が描く先の番の途中で終わる組は測っていない。
#[test]
fn kept_slots_are_not_shared() {
    let world = World::new();
    let seen = |id: u32| world.views.get(&id);
    // 見え方は、資源ごとに (段, 枚, 数) の五組が二段。0 番と 10 番は、違う資源の同じ番。
    let target = |at: usize| world.pick(Role::Target, Some(at));
    let view = |at: usize| world.pick(Role::Unordered, Some(at));
    let drawn = |slots: Vec<Option<Seen<u32>>>| Some(Targets { count: u32::try_from(slots.len()).expect("小さな数"), slots, depth: None });
    let mut pipeline = Pipeline::default();
    let changes = pipeline.output(seen, drawn(vec![target(0)]), None).expect("描く先");
    perform(&mut pipeline, &mut BTreeMap::new(), changes);
    assert!(!pipeline.several_outputs());
    assert_eq!(pipeline.output(seen, None, Some(vec![(0, view(10))])), Err(Clash::Shared), "同じ口の番");
    assert_eq!(pipeline.output(seen, None, Some(vec![(1, view(0))])), Err(Clash::Shared), "同じ画素");
    let changes = pipeline.output(seen, None, Some(vec![(1, view(10))])).expect("重ならない見え方");
    perform(&mut pipeline, &mut BTreeMap::new(), changes);
    assert!(pipeline.several_outputs());
    // 見え方の口が 1 番だけで、描く先が 3 つなら、見え方が途中で終わる。2 つなら 1 番の描く先が空になる。
    let three = |count: usize| drawn([target(0), target(1), target(2)][..count].to_vec());
    assert_eq!(pipeline.output(seen, three(3), Some(vec![(1, view(10))])), Err(Clash::Shared));
    assert!(pipeline.output(seen, three(2), Some(vec![(1, view(10))])).is_ok_and(|changes| changes.contains(&(Slot::Target(1), None)) && changes.contains(&(Slot::OutputView(1), view(10).map(|(id, _)| id)))));
    // 見え方の無い番号が書く口にあれば、黙って進めない。
    assert_eq!(pipeline.output(|_| None, None, Some(vec![(1, view(10))])), Err(Clash::Lost));
    let mut deep = Pipeline::default();
    perform(&mut deep, &mut BTreeMap::new(), vec![(Slot::Depth, Some(1))]);
    assert_eq!(deep.output(|_| None, None, Some(vec![(1, view(10))])), Err(Clash::Lost));
}

/// 作ったばかりの文脈は、何も結び付けず、混ぜる係数は 1、標本は全て。
#[test]
fn a_new_context_is_empty() {
    let new = Pipeline::<u32>::default();
    assert_eq!((new.all(), new.factor, new.mask, new.reference), (Vec::new(), [1.0f32.to_bits(); 4], u32::MAX, 0));
}

/// 一緒に結び付けられない理由は、寸法、枚と標本の数、書くのを止めた深さ、同じ番の順に調べる。
#[test]
fn the_first_mismatch_is_the_reason() {
    let made = |size: [u32; 2], array: u32, samples: u32| plane([size[0], size[1], 1, array, 28, samples, 0, 0, 0x28, 0, 0]).expect("受ける説明");
    let whole = |resource: &Resource<()>, id: u32| check(Role::Target, id, resource, None).expect("受ける見え方");
    let base = made([16, 8], 2, 1);
    let of = |other: &Resource<()>, id: u32| fit(&[(whole(&base, 1), &base), (whole(other, id), other)]);
    assert_eq!(of(&base, 2), Some(Fit::Together));
    assert_eq!(of(&base, 1), Some(Fit::Twice));
    assert_eq!(of(&made([16, 4], 2, 4), 1), Some(Fit::Sizes));
    assert_eq!(of(&made([8, 8], 2, 1), 2), Some(Fit::Sizes));
    assert_eq!([of(&made([16, 8], 3, 1), 1), of(&made([16, 8], 2, 4), 2)], [Some(Fit::Layers); 2]);
    let line = linear([16, 1, 2, 28, 0, 0x28, 0, 0]).expect("受ける説明");
    assert_eq!(of(&line, 2), Some(Fit::Sizes));
    // 高さが 1 の 2D と 1D は、寸法が同じでも次元が違う。
    let flat = made([16, 1], 2, 1);
    assert_eq!(fit(&[(whole(&flat, 1), &flat), (whole(&line, 2), &line)]), Some(Fit::Sizes));
    // 大きさは、見える段のもの。
    let mips = plane([32, 16, 2, 2, 28, 1, 0, 0, 0x28, 0, 0]).expect("受ける説明");
    let small = |mip| check(Role::Target, 2, &mips, Some([28, 5, mip, 0, 2, 0])).expect("受ける見え方");
    assert_eq!([0, 1].map(|mip| fit(&[(whole(&base, 1), &base), (small(mip), &mips)])), [Some(Fit::Sizes), Some(Fit::Together)]);
    // バッファの幅は、バッファの大きさでなく、見える要素の数。
    let bytes = buffer([64, 0, 0x20, 0, 0, 0]).expect("受ける説明");
    let elements = |id, first, count| (check(Role::Target, id, &bytes, Some([28, 1, first, count, 0, 0])).expect("受ける見え方"), &bytes);
    assert_eq!(fit(&[elements(1, 0, 4), elements(2, 4, 8)]), Some(Fit::Sizes));
    assert_eq!(fit(&[elements(1, 0, 4), elements(2, 4, 4)]), Some(Fit::Together));
    // 同じバッファは、範囲が離れていても重なる。
    assert_eq!(fit(&[elements(1, 0, 4), elements(1, 4, 4)]), Some(Fit::Twice));
    let depth = plane([16, 8, 1, 2, 45, 1, 0, 0, 0x40, 0, 0]).expect("受ける説明");
    // 旗 1 は深さを書かない (D3D11_DSV_READ_ONLY_DEPTH)。
    let kept = check(Role::Depth, 3, &depth, Some([45, 4, 1, 0, 0, 2])).expect("受ける見え方");
    assert_eq!(fit(&[(whole(&base, 1), &base), (kept, &depth), (whole(&base, 1), &base)]), Some(Fit::ReadOnly));
    assert_eq!(fit::<u32, ()>(&[]), Some(Fit::Together));
}
