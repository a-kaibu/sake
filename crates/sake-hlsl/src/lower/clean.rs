//! 要らない命令を除き、命令をまとめる。

use sake_num::{Absent, OrAbsent as _};
use crate::numbers::small;
use sake_ordered::{BTreeMap, BTreeSet};

use crate::lower::code::{Base, Cell, Copies, Inst, Op, Out, Step, Target};

/// 値の成分。
type Lane = (usize, u8);

/// `cell` の読む値の成分と、足す番号に使う値の成分。
///
/// # 契約
/// - 後: `cell` の読む値の成分と、足す番号に使う値の成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(Cell) -> Vec<Lane>)]
pub(super) fn reads(cell: Cell) -> Vec<Lane> {
    cell.lane().into_iter().chain(cell.index()).collect()
}

/// 文の読む成分。中の並びは見ない。
///
/// # 契約
/// - 後: 確かめる値・命令の引数・写す値の、書かれた順の並び @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Step) -> Vec<Cell>)]
pub(super) fn sources(step: &Step) -> Vec<Cell> {
    let mut all = Vec::new();
    all.extend(tested(step));
    match step {
        Step::Do(own) => all.extend(own.sources.concat()),
        Step::Copy(copies) => all.extend(copies.iter().map(|&(_, cell)| cell)),
        Step::Hole(_) | Step::If { .. } | Step::Loop(_) | Step::Switch(..) | Step::Break | Step::BreakIf(..) | Step::Continue | Step::Discard(..) | Step::Return => {}
    }
    all
}

/// 出力へそのまま写すだけの文の、元の成分と書き先。
///
/// # 契約
/// - 拒む: 他の文なら `None`
/// - 後: 出力か特別な出力へ写す `mov` なら、その引数と書き先 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Step) -> Option<(&Vec<Cell>, &Out)>)]
pub(super) fn posted(step: &Step) -> Option<(&Vec<Cell>, &Out)> {
    let Step::Do(own) = step else { return None };
    let out = own.only()?;
    let plain = own.op == Op::MOV && !own.saturate && own.array.is_none() && matches!(out.target, Target::Output(_) | Target::Special(_));
    own.sources.first().filter(|_| plain).map(|source| (source, out))
}

/// 命令の読む値の成分。
///
/// # 契約
/// - 後: 命令の読む値の成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Inst) -> Vec<Lane>)]
pub(super) fn needs(own: &Inst) -> Vec<Lane> {
    let mut all = Vec::new();
    if own.array.is_none() {
        for &cell in own.sources.iter().flatten() {
            all.extend(reads(cell));
        }
    }
    for out in own.outs.iter().flatten() {
        if let Target::Array(_, _, index) = out.target {
            all.extend(index);
        }
    }
    all.extend(own.array.and_then(|(_, _, index)| index));
    all
}

/// 全部の並びに `body` をする。内側が先。
///
/// # 契約
/// - 後: 全部の並びに `body` をする。内側が先 @test(sake::guests d3dcompile::the_default_host_matches_windows)
/// - 変える: steps, body
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&mut Vec<Step>, &mut F) -> ())]
pub(super) fn lists<F: FnMut(&mut Vec<Step>)>(steps: &mut Vec<Step>, body: &mut F) {
    for step in steps.iter_mut() {
        match step {
            Step::If { then, other, .. } => {
                lists(then, body);
                lists(other, body);
            }
            Step::Loop(own) => lists(own, body),
            Step::Switch(_, cases) => {
                for (_, own) in cases {
                    lists(own, body);
                }
            }
            Step::Do(_)
            | Step::Copy(_)
            | Step::Hole(_)
            | Step::Break
            | Step::BreakIf(..)
            | Step::Continue
            | Step::Discard(..)
            | Step::Return => {}
        }
    }
    body(steps);
}

/// 全部の文を順に見る。
///
/// # 契約
/// - 後: 全部の文を順に見る @test(sake::guests d3dcompile::the_default_host_matches_windows)
/// - 変える: body
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Step], &mut F) -> ())]
pub(super) fn walk<'a, F: FnMut(&'a Step)>(steps: &'a [Step], body: &mut F) {
    for step in steps {
        body(step);
        match step {
            Step::If { then, other, .. } => {
                walk(then, body);
                walk(other, body);
            }
            Step::Loop(own) => walk(own, body),
            Step::Switch(_, cases) => {
                for (_, own) in cases {
                    walk(own, body);
                }
            }
            Step::Do(_)
            | Step::Copy(_)
            | Step::Hole(_)
            | Step::Break
            | Step::BreakIf(..)
            | Step::Continue
            | Step::Discard(..)
            | Step::Return => {}
        }
    }
}

/// 文そのものが読む成分。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 文そのものが読む成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Step) -> Option<Cell>)]
pub(super) const fn tested(step: &Step) -> Option<Cell> {
    match step {
        Step::If { test, .. } | Step::Switch(test, _) | Step::BreakIf(test, _) | Step::Discard(test, _) => Some(*test),
        Step::Do(_) | Step::Copy(_) | Step::Hole(_) | Step::Loop(_) | Step::Break | Step::Continue | Step::Return => None,
    }
}

/// 穴に写しを入れ、戻らない文の後ろを除く。
///
/// # 契約
/// - 後: 穴に写しを入れ、戻らない文の後ろを除く @test(sake::guests d3dcompile::the_default_host_matches_windows)
/// - 変える: steps
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&mut Vec<Step>, &[Copies]) -> ())]
pub(super) fn fill(steps: &mut Vec<Step>, holes: &[Copies]) {
    lists(steps, &mut |own| {
        let mut made = Vec::new();
        for step in own.drain(..) {
            let ends = matches!(step, Step::Break | Step::Continue | Step::Return);
            match step {
                Step::Hole(at) => {
                    if let Some(copies) = holes.get(at)
                        && !copies.is_empty()
                    {
                        made.push(Step::Copy(copies.clone()));
                    }
                }
                step @ (Step::Do(_) | Step::Copy(_) | Step::If { .. } | Step::Loop(_) | Step::Switch(..) | Step::Break | Step::BreakIf(..) | Step::Continue | Step::Discard(..) | Step::Return) => made.push(step),
            }
            if ends {
                break;
            }
        }
        *own = made;
    });
}

/// 値を書くだけの命令か。
///
/// # 契約
/// - 後: 値を書くだけの命令なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Inst) -> bool)]
fn pure(own: &Inst) -> bool {
    own.outs.iter().flatten().all(|out| matches!(out.target, Target::Value(_)))
}

/// 使われる値の成分。
///
/// # 契約
/// - 後: 使われる値の成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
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
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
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
/// - 変える: own
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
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
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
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
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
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

/// 作った値を外で使わない、外から見える働きの無い繰り返しを除く。
///
/// # 契約
/// - 後: 作った値を外で使わない、外から見える働きの無い繰り返しを除く @test(sake::guests d3dcompile::the_default_host_matches_windows)
/// - 変える: steps
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&mut Vec<Step>) -> ())]
pub(super) fn still(steps: &mut Vec<Step>) {
    let mut found = true;
    while found {
        found = false;
        let all = counts(steps);
        lists(steps, &mut |own| {
            own.retain(|step| {
                let Step::Loop(body) = step else { return true };
                let inside = counts(body);
                let kept = works(body) || makes(body).iter().any(|value| all.get(value) != inside.get(value));
                found |= !kept;
                kept
            });
        });
    }
}

/// 使われない命令と成分を除く。`narrow` なら、物を読む命令の成分も減らす。
///
/// # 契約
/// - 後: 使われない命令と成分を除く。`narrow` なら、物を読む命令の成分も減らす @test(sake::guests d3dcompile::the_default_host_matches_windows)
/// - 変える: steps
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&mut Vec<Step>, bool) -> ())]
pub(super) fn sweep(steps: &mut Vec<Step>, narrow: bool) {
    let keep = wanted(steps);
    lists(steps, &mut |own| {
        own.retain_mut(|step| match step {
            Step::Do(own) => narrowed(own, &keep, narrow),
            Step::Copy(copies) => {
                copies.retain(|(to, _)| keep.contains(to));
                !copies.is_empty()
            }
            Step::If { then, other, nonzero, .. } => {
                if then.is_empty() {
                    core::mem::swap(then, other);
                    *nonzero = !*nonzero;
                }
                !then.is_empty()
            }
            Step::Hole(_) | Step::Loop(_) | Step::Switch(..) | Step::Break | Step::BreakIf(..) | Step::Continue | Step::Discard(..) | Step::Return => true,
        });
    });
}

/// 値の成分ごとの、読まれる数。
///
/// # 契約
/// - 後: 値の成分ごとの、読まれる数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Step]) -> BTreeMap<usize, usize>)]
pub(super) fn counts(steps: &[Step]) -> BTreeMap<usize, usize> {
    let mut made: BTreeMap<usize, usize> = BTreeMap::new();
    let mut add = |(value, _): Lane| {
        let slot = made.entry(value).or_default();
        *slot = slot.saturating_add(1);
    };
    walk(steps, &mut |step| {
        tested(step).into_iter().flat_map(reads).for_each(&mut add);
        match step {
            Step::Do(own) => needs(own).into_iter().for_each(&mut add),
            Step::Copy(copies) => copies.iter().flat_map(|&(_, cell)| reads(cell)).for_each(&mut add),
            Step::Hole(_) | Step::If { .. } | Step::Loop(_) | Step::Switch(..) | Step::Break | Step::BreakIf(..) | Step::Continue | Step::Discard(..) | Step::Return => {}
        }
    });
    made
}

/// 値 `value` を1つの命令だけで作っていれば、並び `own` の中のその命令の位置。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 値 `value` を1つの命令だけで作っていれば、並び `own` の中のその命令の位置 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Step], usize) -> Option<usize>)]
fn maker(own: &[Step], value: usize) -> Option<usize> {
    let mut found = own.iter().enumerate().filter(|(_, step)| {
        matches!(step, Step::Do(own) if own.outs.iter().flatten().any(|out| out.target == Target::Value(value)))
    });
    let (at, _) = found.next()?;
    found.next().is_none().then_some(at)
}

/// 引数 `source` が、積1つだけを読んでいれば、積の引数。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 引数 `source` が、積1つだけを読んでいれば、積の引数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Step], &[Cell], Op, &BTreeMap<usize, usize>) -> Option<(usize, Vec<Vec<Cell>>)>)]
fn factors(own: &[Step], source: &[Cell], times: Op, uses: &BTreeMap<usize, usize>) -> Option<(usize, Vec<Vec<Cell>>)> {
    let first = source.first()?;
    let (value, _) = first.lane()?;
    if first.absolute || source.iter().any(|cell| !cell.mates(*first)) || uses.get(&value) != Some(&source.len()) {
        return None;
    }
    let at = maker(own, value)?;
    let Some(Step::Do(made)) = own.get(at) else { return None };
    let out = made.only()?;
    let (left, right) = made.sources.first().zip(made.sources.get(1))?;
    let twice = times == Op::MUL && made.op == Op::ADD && left == right;
    if (made.op != times && !twice) || made.saturate {
        return None;
    }
    let two = vec![Cell::real(2.0); right.len()];
    let right = if twice { &two } else { right };
    let pick = |all: &[Cell], flip: bool| -> Option<Vec<Cell>> {
        source
            .iter()
            .map(|cell| {
                let (_, lane) = cell.lane()?;
                let (_, from) = out.lanes.iter().find(|(to, _)| *to == lane)?;
                let part = all.get(usize::from(*from)).copied()?;
                Some(match (flip && cell.negative, times == Op::MUL) {
                    (true, true) => part.negate(),
                    (true, false) => part.minus(),
                    (false, _) => part,
                })
            })
            .collect()
    };
    Some((at, vec![pick(left, true)?, pick(right, false)?]))
}

/// 積と和を `mad` にまとめる。
///
/// # 契約
/// - 後: 積と和を `mad` にまとめる @test(sake::guests d3dcompile::the_default_host_matches_windows)
/// - 変える: steps
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&mut Vec<Step>) -> ())]
pub(super) fn fuse(steps: &mut Vec<Step>) {
    let uses = counts(steps);
    lists(steps, &mut |own| {
        for at in 0..own.len() {
            let Some(Step::Do(sum)) = own.get(at) else { continue };
            let (times, plus) = match sum.op {
                Op::ADD if !sum.precise => (Op::MUL, Op::MAD),
                Op::IADD => (Op::IMUL, Op::IMAD),
                _ => continue,
            };
            let Some((left, right)) = sum.sources.first().zip(sum.sources.get(1)) else { continue };
            let found = factors(own, left, times, &uses)
                .map(|found| (found, right.clone()))
                .or_else(|| factors(own, right, times, &uses).map(|found| (found, left.clone())));
            let Some(((from, mut whole), rest)) = found else { continue };
            if from >= at {
                continue;
            }
            whole.push(rest);
            if let Some(Step::Do(sum)) = own.get_mut(at) {
                sum.op = plus;
                sum.sources = whole;
            }
            if let Some(Step::Do(gone)) = own.get_mut(from) {
                gone.outs = [None, None];
            }
        }
        own.retain(|step| !matches!(step, Step::Do(own) if own.outs.iter().all(Option::is_none)));
    });
}

/// 値を読むだけの `mov_sat` を、値を作る命令の印にする。
///
/// # 契約
/// - 後: 値を読むだけの `mov_sat` を、値を作る命令の印にする @test(sake::guests d3dcompile::the_default_host_matches_windows)
/// - 変える: steps
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&mut Vec<Step>) -> ())]
pub(super) fn clamp(steps: &mut Vec<Step>) {
    let uses = counts(steps);
    lists(steps, &mut |own| {
        for at in 0..own.len() {
            let Some(Step::Do(copy)) = own.get(at) else { continue };
            let ([source], Some(out)) = (copy.sources.as_slice(), copy.only()) else { continue };
            if copy.op != Op::MOV || !copy.saturate || copy.array.is_some() || source.iter().any(|cell| !cell.bare()) {
                continue;
            }
            let Some((value, _)) = source.first().and_then(|cell| cell.lane()) else { continue };
            if source.iter().any(|cell| cell.lane().is_none_or(|own| own.0 != value)) || uses.get(&value) != Some(&source.len()) {
                continue;
            }
            let Some(from) = maker(own, value) else { continue };
            let lanes: Vec<(u8, u8)> = source.iter().filter_map(|cell| cell.lane()).enumerate().map(|(to, (_, lane))| (small(to), lane)).collect();
            let out = out.clone();
            if let Some(Step::Do(made)) = own.get_mut(from)
                && from < at
                && floating(made)
                && let Some(first) = made.only_mut()
            {
                let mapped = remapped(&first.lanes, &lanes, &out.lanes);
                *first = Out { target: out.target, lanes: mapped };
                made.saturate = true;
                if let Some(Step::Do(gone)) = own.get_mut(at) {
                    gone.outs = [None, None];
                }
            }
        }
        own.retain(|step| !matches!(step, Step::Do(own) if own.outs.iter().all(Option::is_none)));
    });
}

/// 小数を答える、収められる命令か。
///
/// # 契約
/// - 後: 小数を答える、収められる命令なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Inst) -> bool)]
const fn floating(own: &Inst) -> bool {
    own.fetch.is_none()
        && own.array.is_none()
        && matches!(
            own.op,
            Op::ADD | Op::MUL | Op::MAD | Op::DIV | Op::DP2 | Op::DP3 | Op::DP4 | Op::MIN | Op::MAX | Op::SQRT | Op::RSQ | Op::EXP | Op::LOG | Op::FRC
        )
}

/// 命令の成分から写し先の成分へ、直に書く形。
///
/// # 契約
/// - 後: 命令の成分から写し先の成分へ、直に書く形 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[(u8, u8)], &[(u8, u8)], &[(u8, u8)]) -> Vec<(u8, u8)>)]
fn remapped(made: &[(u8, u8)], middle: &[(u8, u8)], last: &[(u8, u8)]) -> Vec<(u8, u8)> {
    last.iter()
        .filter_map(|&(to, from)| {
            let (_, lane) = middle.iter().find(|own| own.0 == from)?;
            let (_, source) = made.iter().find(|own| own.0 == *lane)?;
            Some((to, *source))
        })
        .collect()
}

/// 出力への写しを、値を作る命令の書き先にする。
///
/// # 契約
/// - 後: 出力への写しを、値を作る命令の書き先にする @test(sake::guests d3dcompile::the_default_host_matches_windows)
/// - 変える: steps
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&mut Vec<Step>) -> ())]
pub(super) fn direct(steps: &mut Vec<Step>) {
    let uses = counts(steps);
    let mut moves: BTreeMap<usize, (Target, Vec<(u8, u8)>)> = BTreeMap::new();
    let mut copied: BTreeSet<usize> = BTreeSet::new();
    walk(steps, &mut |step| {
        if let Step::Copy(copies) = step {
            copied.extend(copies.iter().map(|((value, _), _)| *value));
        }
        let Some((source, out)) = posted(step) else { return };
        let Some((value, _)) = source.first().and_then(|cell| cell.lane()) else { return };
        if source.iter().any(|cell| !cell.bare() || cell.lane().is_none_or(|own| own.0 != value)) || uses.get(&value) != Some(&source.len()) {
            return;
        }
        let lanes = out.lanes.iter().filter_map(|&(to, from)| Some((to, source.get(usize::from(from))?.lane()?.1))).collect();
        moves.insert(value, (out.target.clone(), lanes));
    });
    let mut blocked: BTreeSet<usize> = BTreeSet::new();
    walk(steps, &mut |step| {
        let Step::Do(own) = step else { return };
        for out in own.outs.iter().flatten() {
            let Target::Value(value) = out.target else { continue };
            let Some((_, lanes)) = moves.get(&value) else { continue };
            let spread = own.op.lanewise() && own.fetch.is_none() || own.op.dots();
            let twice = (0..4).any(|lane| lanes.iter().filter(|own| own.1 == lane).count() > 1);
            let turned = lanes.iter().any(|own| own.0 != own.1);
            if (twice && !spread) || (own.fetch.is_some() && turned) {
                blocked.insert(value);
            }
        }
    });
    moves.retain(|value, _| !blocked.contains(value) && !copied.contains(value));
    lists(steps, &mut |own| {
        own.retain(|step| {
            let Step::Do(own) = step else { return true };
            let ([source], Some(out)) = (own.sources.as_slice(), own.only()) else { return true };
            let value = source.first().and_then(|cell| cell.lane()).map(|own| own.0);
            !(own.op == Op::MOV && !matches!(out.target, Target::Value(_)) && value.is_some_and(|value| moves.contains_key(&value)))
        });
        for step in own {
            let Step::Do(own) = step else { continue };
            for out in own.outs.iter_mut().flatten() {
                let Target::Value(value) = out.target else { continue };
                let Some((target, lanes)) = moves.get(&value) else { continue };
                let made = lanes.iter().filter_map(|&(to, lane)| Some((to, out.lanes.iter().find(|own| own.0 == lane)?.1))).collect();
                *out = Out { target: target.clone(), lanes: made };
            }
        }
    });
}

/// 整数の符号を変えるだけの命令を、読む側の印にする。
///
/// # 契約
/// - 後: 整数の符号を変えるだけの命令を、読む側の印にする @test(sake::guests d3dcompile::the_default_host_matches_windows)
/// - 変える: steps
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&mut Vec<Step>) -> ())]
pub(super) fn signs(steps: &mut Vec<Step>) {
    let mut turned: BTreeMap<Lane, Cell> = BTreeMap::new();
    let mut barred: BTreeSet<Lane> = BTreeSet::new();
    walk(steps, &mut |step| {
        barred.extend(tested(step).into_iter().flat_map(reads));
        match step {
            Step::Do(own) => {
                if let (Op::INEG, Some(Out { target: Target::Value(value), lanes }), [source]) = (own.op, own.only(), own.sources.as_slice()) {
                    for &(lane, from) in lanes {
                        if let Some(&cell) = source.get(usize::from(from)) {
                            turned.insert((*value, lane), cell.minus());
                        }
                    }
                }
                if !own.op.signs() {
                    barred.extend(needs(own));
                }
                barred.extend(own.sources.iter().flatten().filter_map(|cell| cell.index()));
            }
            Step::Copy(copies) => barred.extend(copies.iter().flat_map(|&(_, cell)| reads(cell))),
            Step::Hole(_) | Step::If { .. } | Step::Loop(_) | Step::Switch(..) | Step::Break | Step::BreakIf(..) | Step::Continue | Step::Discard(..) | Step::Return => {}
        }
    });
    turned.retain(|lane, cell| !barred.contains(lane) && !matches!(cell.base, Base::Word(_)));
    let values: BTreeSet<usize> = turned.keys().map(|own| own.0).collect();
    let kept: BTreeSet<usize> = barred.iter().map(|own| own.0).filter(|value| values.contains(value)).collect();
    turned.retain(|own, _| !kept.contains(&own.0));
    lists(steps, &mut |own| {
        for step in own {
            let Step::Do(own) = step else { continue };
            for cell in own.sources.iter_mut().flatten() {
                if let Some(&other) = cell.lane().and_then(|lane| turned.get(&lane)) {
                    *cell = if cell.negative { other.minus() } else { other };
                }
            }
        }
    });
}
