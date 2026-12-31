//! 要らない命令を除き、命令をまとめる。

use sake_num::{Absent, OrAbsent as _};
use crate::numbers::small;
use sake_ordered::{BTreeMap, BTreeSet};

use crate::lower::code::{Base, Cell, Copies, Inst, Op, Out, Step, Target};
mod liveness;
pub(super) use liveness::{reads, sources, posted, needs, lists, walk, tested, fill};
mod fusing;
pub(super) use fusing::{still, sweep, counts, fuse, gather, copies_first, clamp, direct, signs};

/// 値の成分。
type Lane = (usize, u8);

/// 値を書くだけの命令か。
///
/// # 契約
/// - 後: 値を書くだけの命令なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Inst) -> bool)]
fn pure(own: &Inst) -> bool {
    own.outs.iter().flatten().all(|out| matches!(out.target, Target::Value(_)))
}

/// 使われる値の成分。
///
/// # 契約
/// - 後: 使われる値の成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Step]) -> BTreeSet<Lane>)]
fn wanted(steps: &[Step]) -> BTreeSet<Lane> {
    let mut makers: BTreeMap<Lane, Vec<Lane>> = BTreeMap::new();
    let mut waiting: Vec<Lane> = Vec::new();
    walk(steps, &mut |step| {
        waiting.extend(tested(step).into_iter().flat_map(reads));
        match step {
            Step::Do(own) if pure(own) => {
                for out in own.outs.iter().flatten() {
                    let Target::Value(value) = out.target else { continue };
                    for &(lane, from) in &out.lanes {
                        let all: Vec<Lane> = if own.op.lanewise() && own.array.is_none() {
                            own.sources.iter().filter_map(|all| all.get(usize::from(from))).flat_map(|&cell| reads(cell)).collect()
                        } else {
                            needs(own)
                        };
                        makers.entry((value, lane)).or_default().extend(all);
                    }
                }
            }
            Step::Do(own) => waiting.extend(needs(own)),
            Step::Copy(copies) => copies.iter().for_each(|&(to, from)| makers.entry(to).or_default().extend(reads(from))),
            Step::Hole(_) | Step::If { .. } | Step::Loop(_) | Step::Switch(..) | Step::Break | Step::BreakIf(..) | Step::Continue | Step::Discard(..) | Step::Return => {}
        }
    });
    let mut made = BTreeSet::new();
    while let Some(lane) = waiting.pop() {
        if made.insert(lane) {
            waiting.extend(makers.get(&lane).into_iter().flatten());
        }
    }
    made
}

/// 書き先 `out` の成分を `keep` だけにする (`whole` なら成分は変えない)。値の書き先で、何も残らなければ `None`。
///
/// # 契約
/// - 後: 上の通り @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(Out, &BTreeSet<Lane>, bool) -> Option<Out>)]
fn kept(mut out: Out, keep: &BTreeSet<Lane>, whole: bool) -> Option<Out> {
    let Target::Value(value) = out.target else { return Some(out) };
    let any = out.lanes.iter().any(|&(lane, _)| keep.contains(&(value, lane)));
    if !whole {
        out.lanes.retain(|&(lane, _)| keep.contains(&(value, lane)));
    }
    any.then_some(out)
}

/// 命令の書く成分を `keep` だけにする。何も残らなければ偽。
///
/// # 契約
/// - 後: 命令の書く成分を `keep` だけにする。何も残らなければ偽 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Inst, &BTreeSet<Lane>, bool) -> bool)]
fn narrowed(own: &mut Inst, keep: &BTreeSet<Lane>, narrow: bool) -> bool {
    if !pure(own) {
        return true;
    }
    let whole = !narrow && own.fetch.is_some();
    for slot in &mut own.outs {
        *slot = slot.take().and_then(|out| kept(out, keep, whole));
    }
    if own.outs.iter().all(Option::is_none) {
        return false;
    }
    if own.op.lanewise() && own.fetch.is_none() {
        let mut used = own.lanes_from();
        used.sort_unstable();
        used.dedup();
        for source in &mut own.sources {
            *source = used.iter().filter_map(|&at| source.get(usize::from(at))).copied().collect();
        }
        for out in own.outs.iter_mut().flatten() {
            for (_, from) in &mut out.lanes {
                *from = used.iter().position(|at| at == from).and_then(|at| u8::try_from(at).ok()).absent(Absent::NotFound, 0);
            }
        }
    }
    true
}

/// 外から見える働きを持つ文か。
///
/// # 契約
/// - 後: 外から見える働きを持つ文なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Step]) -> bool)]
fn works(steps: &[Step]) -> bool {
    let mut found = false;
    walk(steps, &mut |step| {
        found |= match step {
            Step::Do(own) => !pure(own),
            Step::Discard(..) | Step::Return => true,
            Step::Copy(_) | Step::Hole(_) | Step::If { .. } | Step::Loop(_) | Step::Switch(..) | Step::Break | Step::BreakIf(..) | Step::Continue => false,
        };
    });
    found
}

/// 並びの作る値。
///
/// # 契約
/// - 後: 並びの作る値 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Step]) -> BTreeSet<usize>)]
fn makes(steps: &[Step]) -> BTreeSet<usize> {
    let mut made = BTreeSet::new();
    walk(steps, &mut |step| match step {
        Step::Do(own) => made.extend(own.outs.iter().flatten().filter_map(|out| if let Target::Value(value) = out.target { Some(value) } else { None })),
        Step::Copy(copies) => made.extend(copies.iter().map(|own| own.0.0)),
        Step::Hole(_) | Step::If { .. } | Step::Loop(_) | Step::Switch(..) | Step::Break | Step::BreakIf(..) | Step::Continue | Step::Discard(..) | Step::Return => {}
    });
    made
}
