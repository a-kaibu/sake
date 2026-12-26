//! 写すだけの値を、写し先と1つにまとめる。

use sake_num::{Absent, OrAbsent as _};
use crate::numbers::small;
use sake_ordered::{BTreeMap, BTreeSet};

use crate::lower::clean::{counts, lists, posted, walk};
use crate::lower::code::{Base, Cell, Inst, Op, Out, Step, Target};

/// 値の成分。
pub(super) type Lane = (usize, u8);

/// 値だけを写す命令の、写し先と写し元。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 値だけを写す命令の、写し先と写し元 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Inst) -> Option<Vec<(Lane, Lane)>>)]
fn moved(own: &Inst) -> Option<Vec<(Lane, Lane)>> {
    let ([source], Some(out)) = (own.sources.as_slice(), own.only()) else { return None };
    let Target::Value(value) = out.target else { return None };
    if own.op != Op::MOV || own.saturate || own.array.is_some() {
        return None;
    }
    out.lanes
        .iter()
        .map(|&(to, from)| {
            let cell = source.get(usize::from(from)).filter(|cell| cell.bare())?;
            Some(((value, to), cell.lane()?))
        })
        .collect()
}

/// 値ごとの、作り方。
#[derive(Clone, Debug, Default)]
pub(super) struct Made {
    /// 作られる成分。
    pub(super) lanes: BTreeSet<u8>,
    /// 成分の場所を変えられない。
    pub(super) fixed: bool,
    /// ほかの値と1つにできない。
    pub(super) alone: bool,
}

/// 値ごとの作り方。
///
/// # 契約
/// - 後: 値ごとの作り方 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Step]) -> BTreeMap<usize, Made>)]
pub(super) fn makers(steps: &[Step]) -> BTreeMap<usize, Made> {
    let mut made: BTreeMap<usize, Made> = BTreeMap::new();
    walk(steps, &mut |step| match step {
        Step::Do(own) => {
            let both = own.outs.iter().all(Option::is_some);
            for out in own.outs.iter().flatten() {
                if let Target::Value(value) = out.target {
                    let slot = made.entry(value).or_default();
                    slot.lanes.extend(out.lanes.iter().map(|own| own.0));
                    slot.fixed |= own.fetch.is_some();
                    slot.alone |= both;
                }
            }
        }
        Step::Copy(copies) => {
            for &((value, lane), _) in copies {
                let slot = made.entry(value).or_default();
                slot.lanes.insert(lane);
                slot.alone = true;
            }
        }
        Step::Hole(_) | Step::If { .. } | Step::Loop(_) | Step::Switch(..) | Step::Break | Step::BreakIf(..) | Step::Continue | Step::Discard(..) | Step::Return => {}
    });
    made
}

/// 成分 `lane` の新しい名前。
///
/// # 契約
/// - 後: 成分 `lane` の新しい名前 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&BTreeMap<Lane, Lane>, Lane) -> Lane)]
fn renamed(names: &BTreeMap<Lane, Lane>, mut lane: Lane) -> Lane {
    while let Some(&next) = names.get(&lane) {
        lane = next;
    }
    lane
}

/// 引数の成分の名前を変える。
///
/// # 契約
/// - 後: 引数の成分の名前を変える @test(sake::guests d3dcompile::the_default_host_matches_windows)
/// - 変える: cell
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&BTreeMap<Lane, Lane>, &mut Cell) -> ())]
fn turned(names: &BTreeMap<Lane, Lane>, cell: &mut Cell) {
    match &mut cell.base {
        Base::Lane(value, lane) => (*value, *lane) = renamed(names, (*value, *lane)),
        Base::Constant(_, _, _, Some(index)) | Base::Table(_, _, Some(index)) => *index = renamed(names, *index),
        Base::Word(_) | Base::Input(..) | Base::Special(_) | Base::Constant(..) | Base::Table(..) | Base::Thing(..) | Base::Unset(_) | Base::Lost => {}
    }
}

/// 命令の成分の名前を変える。
///
/// # 契約
/// - 後: 命令の成分の名前を変える @test(sake::guests d3dcompile::the_default_host_matches_windows)
/// - 変える: own
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
// Flux の内部エラーでこの関数の中身は読めないので、署名だけを与える。
#[flux_rs::trusted]
#[flux_rs::spec(fn(&BTreeMap<Lane, Lane>, &mut Inst) -> ())]
pub(super) fn renamed_in(names: &BTreeMap<Lane, Lane>, own: &mut Inst) {
    own.sources.iter_mut().flatten().for_each(|cell| turned(names, cell));
    for out in own.outs.iter_mut().flatten() {
        if let Target::Array(_, _, Some(index)) = &mut out.target {
            *index = renamed(names, *index);
        }
        if let Target::Value(value) = out.target {
            for (lane, _) in &mut out.lanes {
                let (next, to) = renamed(names, (value, *lane));
                (out.target, *lane) = (Target::Value(next), to);
            }
            out.lanes.sort_unstable();
        }
    }
    if let Some((_, _, Some(index))) = &mut own.array {
        *index = renamed(names, *index);
    }
}

/// 全部の命令の成分の名前を変える。
///
/// # 契約
/// - 後: 全部の命令の成分の名前を変える @test(sake::guests d3dcompile::the_default_host_matches_windows)
/// - 変える: steps
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&mut Vec<Step>, &BTreeMap<Lane, Lane>) -> ())]
pub(super) fn rename(steps: &mut Vec<Step>, names: &BTreeMap<Lane, Lane>) {
    lists(steps, &mut |own| {
        for step in own.iter_mut() {
            match step {
                Step::Do(own) => renamed_in(names, own),
                Step::Copy(copies) => copies.iter_mut().for_each(|(_, cell)| turned(names, cell)),
                Step::If { test, .. } | Step::Switch(test, _) | Step::BreakIf(test, _) | Step::Discard(test, _) => turned(names, test),
                Step::Hole(_) | Step::Loop(_) | Step::Break | Step::Continue | Step::Return => {}
            }
        }
    });
}

/// 集めた値の成分を、初めから集めた先に作る。
///
/// # 契約
/// - 後: 集めた値の成分を、初めから集めた先に作る @test(sake::guests d3dcompile::the_default_host_matches_windows)
/// - 変える: steps
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
// Flux の内部エラーでこの関数の中身は読めないので、署名だけを与える。
#[flux_rs::trusted]
#[flux_rs::spec(fn(&mut Vec<Step>) -> ())]
pub(super) fn coalesce(steps: &mut Vec<Step>) {
    let mut makers = makers(steps);
    let mut names: BTreeMap<Lane, Lane> = BTreeMap::new();
    let mut packs: BTreeMap<usize, Vec<(Lane, Lane)>> = BTreeMap::new();
    let mut order: Vec<usize> = Vec::new();
    walk(steps, &mut |step| {
        if let Step::Do(own) = step
            && let Some(pairs) = moved(own)
        {
            for (to, from) in pairs {
                if !order.contains(&to.0) {
                    order.push(to.0);
                }
                packs.entry(to.0).or_default().push((to, from));
            }
        }
    });
    for value in order {
        let pairs = packs.remove(&value).absent_default(Absent::NotFound);
        if makers.get(&value).is_none_or(|own| own.alone) {
            continue;
        }
        let sources: BTreeSet<usize> = pairs.iter().map(|&(_, from)| renamed(&names, from).0).collect();
        for source in sources {
            let mapped: BTreeMap<u8, u8> =
                pairs.iter().rev().map(|&(to, from)| (renamed(&names, from), to.1)).filter(|own| own.0.0 == source).map(|own| (own.0.1, own.1)).collect();
            let Some(own) = makers.get(&source) else { continue };
            let turned = mapped.iter().any(|(from, to)| from != to);
            if source == value || own.alone || (own.fixed && turned) || !own.lanes.iter().all(|lane| mapped.contains_key(lane)) {
                continue;
            }
            let fixed = own.fixed;
            for (from, to) in mapped {
                names.insert((source, from), (value, to));
            }
            if let Some(slot) = makers.get_mut(&value) {
                slot.fixed |= fixed;
            }
        }
    }
    rename(steps, &names);
    lists(steps, &mut |own| {
        own.retain_mut(|step| {
            let Step::Do(own) = step else { return true };
            let Some(pairs) = moved(own) else { return true };
            let Some(out) = own.only_mut() else { return true };
            out.lanes.retain(|&(lane, _)| pairs.iter().any(|&(to, from)| to.1 == lane && to != from));
            !out.lanes.is_empty()
        });
    });
}

/// 出力に写すだけの、分かれ道で決まる値を、分かれ道の中で出力に書く。`switch` で決まる値はそのままにする。
///
/// # 契約
/// - 後: 出力に写すだけの、分かれ道で決まる値を、分かれ道の中で出力に書く。`switch` で決まる値はそのままにする @test(sake::guests d3dcompile::the_default_host_matches_windows)
/// - 変える: steps
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&mut Vec<Step>) -> ())]
pub(super) fn early(steps: &mut Vec<Step>) {
    let uses = counts(steps);
    let mut copied: BTreeSet<usize> = BTreeSet::new();
    walk(steps, &mut |step| {
        if let Step::Copy(copies) = step {
            copied.extend(copies.iter().map(|((value, _), _)| *value));
        }
    });
    walk(steps, &mut |step| {
        if let Step::Switch(_, cases) = step {
            for copies in cases.iter().flat_map(|own| &own.1).filter_map(|step| if let Step::Copy(copies) = step { Some(copies) } else { None }) {
                for ((value, _), _) in copies {
                    copied.remove(value);
                }
            }
        }
    });
    let mut goals: BTreeMap<usize, (Target, Vec<(u8, u8)>)> = BTreeMap::new();
    walk(steps, &mut |step| {
        let Some((source, out)) = posted(step) else { return };
        let lanes: Option<Vec<Lane>> = source.iter().map(|cell| cell.lane().filter(|_| cell.bare())).collect();
        let Some(lanes) = lanes else { return };
        let Some(&(value, _)) = lanes.first() else { return };
        if copied.contains(&value) && lanes.iter().all(|own| own.0 == value) && uses.get(&value) == Some(&source.len()) {
            let lanes = out.lanes.iter().filter_map(|&(to, from)| Some((to, lanes.get(usize::from(from))?.1))).collect();
            goals.insert(value, (out.target.clone(), lanes));
        }
    });
    lists(steps, &mut |own| {
        let mut made = Vec::new();
        for step in own.drain(..) {
            match step {
                Step::Copy(copies) => {
                    let (out, rest): (Vec<_>, Vec<_>) = copies.into_iter().partition(|((value, _), _)| goals.contains_key(value));
                    let mut groups: Vec<(Target, Vec<(u8, Cell)>)> = Vec::new();
                    for ((value, lane), cell) in out {
                        let Some((target, lanes)) = goals.get(&value) else { continue };
                        for &(to, _) in lanes.iter().filter(|own| own.1 == lane) {
                            match groups.iter_mut().find(|own| own.0 == *target && own.1.first().is_some_and(|own| own.1.mates(cell))) {
                                Some((_, own)) => own.push((to, cell)),
                                None => groups.push((target.clone(), vec![(to, cell)])),
                            }
                        }
                    }
                    made.extend(groups.into_iter().map(|(target, cells)| Step::Do(written(target, &cells))));
                    if !rest.is_empty() {
                        made.push(Step::Copy(rest));
                    }
                }
                Step::Do(own) if !matches!(own.outs.first(), Some(Some(Out { target: Target::Value(_), .. }))) && own.op == Op::MOV => {
                    let value = own.sources.first().and_then(|all| all.first()).and_then(|cell| cell.lane()).map(|own| own.0);
                    if !value.is_some_and(|value| goals.contains_key(&value)) {
                        made.push(Step::Do(own));
                    }
                }
                step @ (Step::Do(_) | Step::Hole(_) | Step::If { .. } | Step::Loop(_) | Step::Switch(..) | Step::Break | Step::BreakIf(..) | Step::Continue | Step::Discard(..) | Step::Return) => made.push(step),
            }
        }
        *own = made;
    });
}

/// `target` に成分 `cells` を写す命令。
///
/// # 契約
/// - 後: `target` に成分 `cells` を写す命令 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(Target, &[(u8, Cell)]) -> Inst)]
pub(super) fn written(target: Target, cells: &[(u8, Cell)]) -> Inst {
    let lanes = cells.iter().enumerate().map(|(at, own)| (own.0, small(at))).collect();
    let sources = vec![cells.iter().map(|own| own.1).collect()];
    Inst { op: Op::MOV, precise: false, saturate: false, outs: [Some(Out { target, lanes }), None], sources, fetch: None, array: None }
}
